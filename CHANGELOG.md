# Changelog

All notable changes to this repo are recorded here. The format follows Keep a Changelog.

## [Unreleased]

### Added (M1 contracts)

- `record`: one-time factory link, circle registration by the factory only, append-only `log` and `log_finish`, member summaries, admin transfer and time-locked upgrades.
- `circle`: join with collateral, start, on-time and late contributions logged to the record, `close_round` covering missed payments from collateral and tracking debts, payouts that settle the recipient's debt first, compensation of short pots when the circle finishes, and withdrawals.
- `factory`: `create_circle` deploying the installed circle wasm and registering it in the same transaction, `set_circle_wasm`, admin transfer and time-locked upgrades.
- Scenario tests: a full 5-member rotation, a late payment, a missed payment covered by collateral, a default recovered from the defaulter's payout, and a debt never recovered; every scenario checks that no money is created or lost.
- `scripts/deploy-testnet.sh`, the first testnet deployment in `deployments/testnet.json`, and `scripts/rotation-testnet.sh`, which runs a full circle on testnet with three-minute rounds (the contracts accept rounds from one minute).

### Added (M0 bootstrap)

- M0: full specification of the `factory`, `circle` and `record` contracts in `SPEC.md`, including payout, collateral, debt and compensation rules and what the record guarantees.
- `kolocred-types` with the circle limits and `validate_config`, the one place circle rules are checked.
- Constructors and views for `factory`, `circle` and `record`, with their error codes.
- CI: format, clippy, wasm build, size budgets, tests, coverage, dependency audit and secret scan.
