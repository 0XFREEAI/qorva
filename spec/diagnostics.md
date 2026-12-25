# CLI and diagnostics

Core commands are `qorva check <file>`, `qorva run <file>`, `qorva simulate <file>`, `qorva --help` and `qorva --version`. `--json` may appear before or after check/run/simulate arguments. Unsupported commands fail. A negative integer program result still means successful process execution.

| Process exit | Meaning |
| --- | --- |
| 0 | Check completed or program returned successfully |
| 1 | Lexical, parse or static error |
| 2 | Unsupported command or invalid arguments |
| 3 | Runtime trap, authorization failure, cancellation or execution limit |
| 4 | File read, size or UTF-8 input failure |
| 5 | Unhandled guest error from a simulated entry |
| 6 | Policy, admission, verification or replay rejection |

Human diagnostics go to stderr. In JSON mode each check/run/simulate command emits one JSON object on stdout and no human diagnostic on stderr. Help and version output remain textual.

Schema version 1 success records have `schema_version`, `status` and, for run, `value`. `checked` means the static pipeline accepted the source. `returned` means the interpreter produced an integer or Boolean.

```json
{"schema_version":1,"status":"returned","value":42}
```

Errors have `status: "error"` and `diagnostic` containing `code`, `severity`, `message`, `file`, `span.start`, `span.end`, `line` and `column`. Input and usage errors use an empty file and a zero-length span. Messages may change. Codes are the machine-facing identifiers.

Static codes are `E_LEX`, `E_PARSE`, `E_INT`, `E_TYPE`, `E_NAME`, `E_ARITY`, `E_DUPLICATE`, `E_IMMUTABLE`, `E_MAIN`, `E_RECURSION` and `E_LIMIT`. CLI codes are `E_USAGE` and `E_INPUT`. Runtime codes are `R_OVERFLOW`, `R_ZERO`, `R_FUEL`, `R_ITERATIONS` and `R_DEPTH`.

The compiler currently returns the first error. Multi-error recovery, fixes, related locations and diagnostic explanations are deferred.


## Transaction profile

Static errors include `E_MOVE`, `E_DROP`, `E_JOIN` and `E_EFFECT`. A static failure occurs before a transaction begins. The JSON status is `error`.

Ordinary simulation outputs `committed` with a value or `rolled_back` with a diagnostic. Both include balances (source, destination, remaining allowance), events and obligations. The example fixture is specified in [vault semantics](vault.md).

- `G_ERR` identifies a top-level guest error. Its message includes the integer payload.
- `R_PROFILE` rejects a command and entry signature mismatch.
- `R_ISSUER`, `R_POLICY`, `R_REVOKED`, `R_PRINCIPAL` and `R_EXPIRED` reject inadmissible grants.
- `R_OPERATION`, `R_SOURCE`, `R_ASSET`, `R_DESTINATION`, `R_AMOUNT`, `R_BUDGET` and `R_FUNDS` reject an unauthorized or unfunded move.
- `R_CANCELLED` identifies host cancellation. `R_CONSERVATION` and `R_MOVED` are defensive runtime checks.


## Strict policy commands

See [policy verification](policy.md) for the command forms. `verify --json` emits the full report with status `checked` or `rejected` and separate property results. `inspect --security-abi` prints metadata. `replay` emits `reproduced` on an exact match, including a reproduced rejection. Strict `simulate` prints a committed receipt or a diagnostic.

`E_POLICY` rejects malformed policy inputs, including unknown voting domains. `E_SCHEMA` rejects unsupported policy versions. `E_BINDING` identifies missing local identity evidence. `E_ADMISSION` rejects an incomplete review or missing host trust. `E_VOTE` rejects duplicate approvals. `E_REPLAY` identifies mismatched canonical evidence. Runtime diagnostics `R_AUTH_REQUIRED` and `R_GUARD` distinguish missing review from insufficient votes.


## Migration commands

[Migration](migration.md) adds `diff` and `migrate`. A static comparison returns `eligible` or `rejected` and a structured difference. Migration emits `migrated` and a receipt on success. Admission failure exits 6. Invalid flags exit 2. A simulated payment trap exits 3.

- `E_VERSION`, `E_REVIEW`, `E_PROGRAM`, `E_IDENTITY`, `E_BUDGET` and `E_EXPANSION` identify transition blockers.
- `E_GOVERNANCE`, `E_REVOKED`, `E_INSTANCE` and `E_APPROVAL` reject invalid authority.
- `E_STATE`, `E_STALE`, `E_OBLIGATION` and `E_PENDING` reject inconsistent state, expired snapshots or invalid obligation changes.
- `E_EXPIRED`, `E_CLOCK` and `E_NONCE` enforce the live deadline, monotonic logical slot and next nonce. `R_CANCELLED` stops publication at the final cancellation checkpoint.
