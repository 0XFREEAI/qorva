# CLI and diagnostics

Supported commands are `qorva check <file>`, `qorva run <file>`, `qorva --help` and `qorva --version`. `--json` may appear before or after check/run arguments. Unsupported commands fail. A negative integer program result still means successful process execution.

| Process exit | Meaning |
| --- | --- |
| 0 | Check completed or program returned successfully |
| 1 | Lexical, parse or static error |
| 2 | Unsupported command or invalid arguments |
| 3 | Runtime trap or execution limit |
| 4 | File read, size or UTF-8 input failure |

Human diagnostics go to stderr. In JSON mode each check/run command emits one JSON object on stdout and no human diagnostic on stderr. Help and version output remain textual.

Schema version 1 success records have `schema_version`, `status` and, for run, `value`. `checked` means this R0 static pipeline accepted the source. `returned` means the interpreter produced an integer or Boolean.

```json
{"schema_version":1,"status":"returned","value":42}
```

Errors have `status: "error"` and `diagnostic` containing `code`, `severity`, `message`, `file`, `span.start`, `span.end`, `line` and `column`. Input and usage errors use an empty file and a zero-length span. Messages may change. Codes are the machine-facing identifiers.

Static codes are `E_LEX`, `E_PARSE`, `E_INT`, `E_TYPE`, `E_NAME`, `E_ARITY`, `E_DUPLICATE`, `E_IMMUTABLE`, `E_MAIN`, `E_RECURSION` and `E_LIMIT`. CLI codes are `E_USAGE` and `E_INPUT`. Runtime codes are `R_OVERFLOW`, `R_ZERO`, `R_FUEL`, `R_ITERATIONS` and `R_DEPTH`.

The compiler currently returns the first error. Multi-error recovery, fixes, related locations and diagnostic explanations are deferred.
