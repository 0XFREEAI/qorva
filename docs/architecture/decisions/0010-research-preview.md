# ADR 0010 — Research preview evidence

Accepted for M9.

## Decision

Compare two frozen release builds from the same normalized text inputs, with separate source roots, Cargo target directories and SBF outputs. Pin the host toolchain and remap build paths during native compilation. Compare the complete release artifact set, then compare independently assembled ZIPs. Only fixed, explicitly named deliverables enter the archive. Never edit result bytes to turn a mismatch into a pass.

Use the [public deployment mapping](../../../examples/solana-public.json) for deterministic generation. The local validator test requires disposable private signers, so it generates new public mappings and new binaries. The two tests answer different questions.

## Boundaries

The recorded native artifacts target one Linux x86_64 environment. Manifest review hashes include the host executable identity. Six portable files have separate cross-platform checks. CI runs the native double build without requiring Agave. The full local gate additionally builds two Solana ELFs with the official toolchain.

Report raw process timings, pinned dependencies and review status alongside the [reproduction instructions](../../preview.md). Only the tested profile is a candidate for independent review. A digest identifies content and cannot authenticate the publisher.
