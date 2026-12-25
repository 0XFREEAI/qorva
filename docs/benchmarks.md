# Process latency · M9

[Raw nanosecond samples](evidence/m9-benchmarks.json) · [Measurement program](../tools/preview/measure.py) · [Build identities](evidence/m9-rebuild.json)

The reference run used the two native binaries from the byte-matched Linux release and the pinned Q-Day adapter. Each number includes launching a new process. For example, a guarded Wasm payment took a median **30.318 ms** to start the CLI, check inputs, rebuild and validate the artifact, execute the payment and return JSON. This measurement includes much more than guest instruction execution.

| Workload | Median (ms) | p95 (ms) | Required outcome |
| --- | ---: | ---: | --- |
| Scalar interpreter | 1.816 | 2.017 | Return 42 |
| Guarded simulation | 26.561 | 27.721 | Commit 25 units |
| Policy verification | 26.848 | 27.805 | All eight findings checked |
| Insufficient approvals | 26.757 | 28.745 | Exit 3, `R_GUARD` |
| Migration comparison | 27.135 | 28.471 | Eligible across eight vote masks |
| Guarded Wasm | 30.318 | 32.297 | Balances 75 / 25 and allowance 35 |
| Differential execution | 30.028 | 31.440 | Both engines agree on payment |
| Durable proposal | 17.187 | 18.933 | New SQLite record with the exact intent |
| Q-Day fresh evidence | 379.288 | 398.821 | Verify the 17 signed records offline |
| Q-Day retained evidence | 375.261 | 383.068 | Verify the 16 signed records offline |

## Method

- AMD Ryzen 7 5800H, 16 logical CPUs, 12,541,169,664 bytes of visible guest RAM. Ubuntu 24.04 under WSL2, Linux 6.6.87.2, glibc 2.39, x86_64. Release profile with Rust 1.98.1, Python 3.12.3 and Node 26.1.0.
- Three unrecorded warmups per workload followed by 31 measured runs each. Workloads run sequentially with the starting case rotated each round. The 95th percentile uses the 30th observation in sorted order. The table rounds to 0.001 ms. No samples were discarded as outliers.
- The monotonic timer starts before process launch and stops after stdout, stderr and exit status have been collected. JSON decoding and result checks by the Python harness happen outside that interval. Unexpected status, output or diagnostics abort measurement.
- The Wasm bundle and SQLite policy are prepared once outside timing. Each proposal uses a distinct nonce in the same database. Q-Day uses two saved devnet evidence files and no live requests. Compiler work runs on local files in the Linux filesystem. OS file caches may be warm.
- The workloads use the [scalar example](../examples/hello.qorva), [guarded program](../examples/guarded.qorva), treasury policies, M8 fixture and M7 signed records. The report records input digests, host executable hashes, raw timings, minimum, maximum, median and p95.

## Reproduce

Use the [preview setup](preview.md) and installed adapter dependencies. Point `--bin-dir` at a verified extracted build or a fresh release build and choose a new output file.

```sh
python3 tools/preview/measure.py --bin-dir target/release --warmups 3 --samples 31 --out target/my-run.json
python3 tools/preview/verify.py
```

The second command checks the committed reference evidence. The measurement program validates each new run before writing it. Compare machine, workload and binary identities before interpreting differences. These observations do not measure sustained throughput, validator latency, transaction fees, online recovery speed or cryptographic primitive performance. Small differences between runs can reflect scheduling and cache effects.
