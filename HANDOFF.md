# Handoff

The state of this repo for whoever works on it next, human or agent. Rewrite this file at the end of every working session; do not append a diary. Keep it under one screen.

Last updated: 2026-12-04

## Status

Owner accounts: the GitHub organization `kolocred-labs` has two owners, **OTimileyin** and **Pafekzy**. Work done by agents for OTimileyin is committed as `OTimileyin <279148355+OTimileyin@users.noreply.github.com>`; Pafekzy commits his own work under his own account. No AI co-author lines; merges are done locally (`docs/standards/11-wave-launch.md`, Part A).

M0 bootstrap is done: `SPEC.md` is complete for all three contracts, the workspace builds, each contract has its constructor, views and error codes with tests, and CI runs format, clippy, wasm build, size budgets, tests, coverage, audit and secret scan.

## Done in the last session

- `SPEC.md`: factory, circle and record in full, including the schedule (due, late, closed), collateral, debts, withheld payouts, compensation on finish, conservation, and what the record guarantees.
- `kolocred-types`: limits (3 to 20 members, rounds of 60 s to 90 days, grace shorter than a round), `CircleConfig`, `Outcome`, `validate_config` with tests.
- Constructors: `record(admin)`, `circle(config, record)` re-checking the rules, `factory(admin, circle_wasm, record)`.
- Decisions: record guarantees after reading the competing circle contracts, collateral and debts, one-minute rounds, Windows GNU builds, two accepted audit advisories.

## In progress

- Nothing uncommitted.

## Next step

M1, in this order (each a few small commits, spec already written): `record` (`set_factory`, `register_circle`, `log`, `log_finish`, views, admin transfer and upgrades); `circle` (join, start, contribute, close_round, finish, withdraw, views); `factory` (`create_circle` deploying the real circle wasm and registering it, `set_circle_wasm`, admin and upgrades); tests for a full 5-member rotation, a late payment, a missed payment paid from collateral, a default with compensation, and conservation; `scripts/deploy-testnet.sh`; a scripted testnet rotation with one-minute rounds.

## Open questions

- Which repos or issues Pafekzy takes on, so two people never change the same files at once (suggested: `kolocred-credit-api`).
- Testnet asset for the scripted rotation: a test USDC issued by the deployer, as CropVane did, unless the owners prefer Circle's testnet USDC.

## Things that will bite you

- Savings circles are already well covered in Drips Wave (about 9 approved repos on 2026-12-04: Ajosave, OpenAjo, CircleUp, Moistello, EsuStellar and others). KoloCred must stand out on what they do not do well: a trustworthy, append-only contribution record per member and a credit API that lenders can query only with the member's consent. Do not copy their features or names.
- On Windows, set `RUSTUP_TOOLCHAIN=1.100.0-x86_64-pc-windows-gnu`; otherwise rustup starts downloading the MSVC toolchain. When a test uses another contract's crate as a dev-dependency, the Windows GNU linker can fail with "export ordinal too large"; CropVane worked around it with a linker wrapper used per command, never in repo config.
- `circle` tests in M1 need the real token: register a Stellar Asset Contract in tests and mint to members.

## Do not change without asking

- The repo and organization names, and the record guarantees in `SPEC.md` ("What this design guarantees").
