# M2 simulated vault

Author — 0xFree

## Run a transfer

```sh
cargo run --locked --bin qorva -- simulate examples/vault.qorva --json
```

Each CLI simulation starts from the same disposable fixture. Asset 7 has 100 units in account 1 and zero in account 2. Principal 42 receives one transfer grant for at most 40 units. Policy version 1 in domain 10 has 60 units of cumulative allowance. Revocation epoch starts at 0. The trusted context uses logical slot 50 and the grant expires at slot 100.

| Source file | Outcome | Source | Destination | Allowance left | Events |
| --- | --- | ---: | ---: | ---: | ---: |
| [vault](../examples/vault.qorva) | Committed 25 | 75 | 25 | 35 | 1 |
| [wrong destination](../conformance/wrong_destination.qorva) | Rejected after withdrawal | 100 | 0 | 60 | 0 |
| [rollback](../conformance/rollback.qorva) | Returned `err(91)` after deposit | 100 | 0 | 60 | 0 |
| [double move](../conformance/double_move.qorva) | Rejected at compile time | — | — | — | — |

Run a negative fixture by substituting its path in the command. The JSON includes the committed balances, committed events and an empty list of external obligations for each executed simulation. A guest can return any integer in `ok`. Use balance changes and the host-created event to determine what actually moved.

## Language contract

A simulated entry has one immutable `Cap` parameter and returns `Result`. A plain `run` never issues authority. Both profiles use the same checker, evaluation order and limits.

| Type | Binding and use |
| --- | --- |
| `Int`, `Bool` | Copyable, optionally mutable. |
| `Cap` | Opaque affine grant. May be left unused. Reading it moves it. |
| `Asset` | Opaque linear quantity for this vault and transfer. Move or deposit exactly once. |
| `Result` | Built-in linear tagged value, either `ok(Int)` or `err(Int)`. Match or propagate exactly once. |

The three move-only types prohibit mutable bindings, comparison and implicit copying. They can cross function boundaries by move. Moving a capability through a helper preserves the same host authority. No delegation, borrowing, mint, burn, arbitrary serialization, external imports or guest constructor for assets or capabilities exists. Other owned types, validators, secret handles and evidence are deferred.

| Built-in | Result | Required effects |
| --- | --- | --- |
| `withdraw(Cap, source: Int, asset: Int, amount: Int)` | `Asset` | read, write, move, spend |
| `deposit(Asset, destination: Int)` | Credited units as `Int` | read, write, move |
| `ok(Int)`, `err(Int)` | `Result` | none |

`read` covers policy and account reads, `write` covers staged state and events, `move` covers vault asset movement, and `spend` covers capability use and allowance reservation. Pure lexical moves have no host effect. Infer the union of direct and transitive effects over all calls, including dead branches. Each function's declared set must include that union. Omitted declarations mean the empty set. Extra declared effects grant no authority. Duplicate and unknown labels fail. The four built-in names cannot be redefined as functions.

```qorva
module handled
fn main(c: Cap) -> Result effects(read, write, move, spend) {
    let a = withdraw(c, 1, 7, 10)
    let n = deposit(a, 2)
    match err(n) {
        ok(x) { ok(x) }
        err(e) { ok(e) }
    }
}
```

This handled error commits the earlier transfer. Match consumes the result and binds its integer payload in the selected arm. Both arms are mandatory in the order shown. An unhandled top-level `err` rolls back. Runtime traps bypass match.

### Control flow

The checker tracks live move-only bindings by lexical slot. Using a moved binding fails even when another binding has the same name in an inner scope. An ordinary block exit must account for each local linear value. Explicit returns check every enclosing scope of the function plus linear values already evaluated in partially constructed calls. Returning a linear value moves it to the caller. The same rules apply when returning an error.

Continuing paths at each conditional or match must agree on types and live outer resources. A returning path has no continuing state. A short-circuited operand cannot conditionally consume an outer resource on a continuing path. A repeat body must preserve its incoming live set on every back edge. The zero-iteration path always exists. The count expression executes once before this check applies. Even a statically obvious branch or single iteration is checked conservatively.

## Host and transaction contract

The [Rust embedding](../crates/qorva/src/vault.rs) retains state across calls on one `Vault`. Constructor inputs set nonnegative balances and allowance, distinct account identities and a single asset policy. The host authenticates the caller, supplies a trustworthy monotonic logical slot and issues a non-cloneable `Grant`. The grant captures the issuing instance, principal, accounts, asset, policy version, domain, revocation epoch, operation, amount ceiling and exclusive expiry. The host consumes this handle on any attempt. Reissue for retries. The guest cannot issue or refresh it.

1. Check the entry profile, vault identity, policy, revocation, principal and expiry. `revoke_all` invalidates outstanding grants in this vault. `advance_version` requires an increasing version. Neither resets the budget.
2. Copy committed balances and allowance to private working state. Withdrawal requires a transfer grant, matching source and asset, positive amount within both per-grant and remaining limits, and sufficient funds. An inspection grant cannot withdraw. Reserve the budget and debit the source.
3. Deposit consumes the moved asset, checks the destination, credits with checked arithmetic and stages one event. The single grant permits at most one transfer. Dropping the grant unused permits an unchanged successful transaction.
4. On top-level success, independently check event identity, scope and amount. For amount A, require source decrease = destination increase = allowance decrease = A. Use A = 0 without a transfer. Verify the total using widened integers. The event contains the principal, accounts, asset, amount, version, domain and epoch.
5. After the last cancellation check, publish the event and balances under exclusive mutable access. The receipt contains the guest result, committed balances and this transaction's optional event. Earlier events remain unchanged. Host event history grows with committed transfers.

`execute_with_cancel` lets a trusted test host cancel at `BudgetReserved`, `Debited`, `Credited`, `EventStaged` or `BeforeCommit`. Every error before publication discards the entire working state. This includes a guest error, authorization failure, arithmetic trap, execution limit, conservation failure or cancellation. An asset in transit returns to its pre-transaction owner through that discard. Tests interrupt each stage after an earlier commit and retry with fresh authority.

Atomicity is local to the live process. There is no persistent journal, recovery after process exit, durable receipt, external call, signing or settlement. The trusted cancellation callback must remain observational and must not perform external work. No real assets are involved.

See the [architecture decision](../docs/architecture/decisions/0003-simulated-vault.md), [ownership tests](../crates/qorva/tests/resources.rs) and [transaction tests](../crates/qorva/tests/vault.rs).
