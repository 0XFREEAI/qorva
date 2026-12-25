# Evaluation and type rules

Operands and call arguments evaluate left to right. `&&` and `||` short circuit. `if` evaluates only the selected branch. The interpreter carries early returns through any surrounding expression or nested block until the current function boundary.

Each function creates an isolated lexical environment. Parameters and outer body declarations share a static scope. A binding cannot be repeated in one scope. Nested scopes may shadow an outer binding. Assignment updates the nearest binding and requires `mut`. Types never change after binding. Parameters are immutable.

Arithmetic operates on signed 64-bit integers. Addition, subtraction, multiplication and negation trap on overflow. Division truncates toward zero. Remainder follows the dividend sign. Division and remainder by zero trap. Both minimum-integer division and remainder by negative one trap. No debug/release overflow behavior difference is intended.

Ordering requires two integers. Equality requires two values of the same public type. Logical operations require Booleans. Conditions require Boolean values. A `let` annotation must match the inferred value type. Each function body must produce its declared type through a tail expression or an unconditional return on all paths.

The checker uses internal unit and never types. They cannot appear in public signatures. Empty blocks and loops produce unit. Return expressions produce never, which can merge with another branch type. Without an `else`, the alternative branch is unit. Unit cannot be bound or compared. Unannotated bindings whose initializer has only returning paths are conservatively rejected. The checker continues validating unreachable statements.

`repeat count { body }` evaluates the integer count once. Counts must fall within the runtime limit, including zero. Each iteration receives a fresh local scope. Mutations to enclosing variables persist within that function invocation. A return exits the function. The checker never assumes the loop executes, even when its count is a positive literal, so a return solely inside a loop does not satisfy the function return obligation.

R0 has no persistent guest state, assets, external effects or transactional commit model. A trap discards the invocation's local environment. Atomic persistent state rollback belongs to M2 and is not implemented here.

## Limits

| Input or execution resource | Limit |
| --- | ---: |
| UTF-8 source bytes | 262,144 |
| Tokens excluding EOF | 32,768 |
| Parser nesting and checker expression depth | 64 |
| Function definitions | 64 |
| Total declared locals and parameters per function | 256 |
| Default repeat count per loop | 10,000 |
| Default interpreter steps | 1,000,000 |
| Default call depth | 64 |
| Combined active expression evaluations across calls | 128 |

Steps are charged for calls, blocks, statements and expression evaluation, including empty loop bodies. This is a reference interpreter budget, not Solana compute units. The embedding API can lower limits or change step and iteration budgets. Call depth is capped at 64 even if a caller requests more. A program may pass static checking and encounter a depth or iteration trap at runtime.

Byte spans are zero-based and half-open. Human locations are one-based Unicode-character columns. CRLF counts as one newline with CR treated as a character within its line. The CLI bounds file reads and rejects invalid UTF-8 before compilation.
