# Contributing

Read the implemented grammar, semantics, threat model and current milestone before changing behavior. Add a specification decision for language changes. Keep future roadmap features clearly labeled.

Run formatting, workspace checking, tests and clippy with the pinned toolchain, then `python tools/check_cli.py`. Use `--locked` for reproducible builds. Preserve tests that expose defects and fix the underlying behavior.

Original project authorship is 0xFree. Retain attribution and license notices for contributions and dependencies. Do not include credentials or real wallet material in source, fixtures or diagnostics.

For release-facing changes follow the [M9 guide](docs/preview.md). Add a positive example and the matching rejection or rollback check. Run the release CLI, preview conformance and mutation gates, and verify the evidence. Rebuild and remeasure when the source identity changes. Never edit a digest or timing summary just to clear a check. Document intentional fixture changes and retain the old results in Git history.
