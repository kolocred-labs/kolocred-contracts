# Changelog

All notable changes to this repo are recorded here. The format follows Keep a Changelog.

## [Unreleased]

### Added

- M0: full specification of the `factory`, `circle` and `record` contracts in `SPEC.md`, including payout, collateral, debt and compensation rules and what the record guarantees.
- `kolocred-types` with the circle limits and `validate_config`, the one place circle rules are checked.
- Constructors and views for `factory`, `circle` and `record`, with their error codes.
- CI: format, clippy, wasm build, size budgets, tests, coverage, dependency audit and secret scan.
