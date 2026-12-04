# Handoff

The state of this repo for whoever works on it next, human or agent. Rewrite this file at the end of every working session; do not append a diary. Keep it under one screen.

Last updated: 2026-12-04

## Status

Owner accounts: the GitHub organization `kolocred-labs` has two owners, **OTimileyin** and **Pafekzy**. Work done by agents for OTimileyin is committed as `OTimileyin <279148355+OTimileyin@users.noreply.github.com>`; Pafekzy commits his own work under his own account. No AI co-author lines; merges are done locally (`docs/standards/11-wave-launch.md`, Part A).

M1 is done: `record`, `circle` and `factory` implement everything in `SPEC.md`, with 51 tests including the scenario tests, and they are deployed on testnet (`deployments/testnet.json`). `scripts/rotation-testnet.sh` plays a full five-member circle on testnet.

## Done in the last session

- `record`: factory link, registration by the factory only, append-only `log` and `log_finish`, summaries, admin transfer, time-locked upgrades.
- `circle`: join, start, contribute (on time or late), `close_round` with collateral, debts and payouts, finish with compensation, withdraw, views.
- `factory`: `create_circle` deploying and registering in one transaction, `set_circle_wasm`, admin, upgrades.
- Spec: member state in one instance entry, compensation order, event encoding.
- CI builds the wasm before clippy, tests and coverage, because the factory's tests deploy the real circle wasm.

## In progress

- Nothing uncommitted.

## Next step

M4 for this repo: `THREAT_MODEL.md` (organizer collusion, collateral sizing, privacy of records, issuer freeze) and the Wave issues listed in `docs/PROJECT_PLAN.md` ("Starter issues"), plus a batched finish for large circles. The app (`kolocred-app` M3) is the next build milestone across the project.

## Open questions

- Testnet asset: the deployer's test USDC is used now; switch to Circle's testnet USDC only if the owners want it.

## Things that will bite you

- Savings circles are already well covered in Drips Wave (Ajosave, OpenAjo, CircleUp, Moistello, EsuStellar and others). KoloCred stands out on the trustworthy record and consented lender access; keep the guarantees in `SPEC.md` intact.
- Run `stellar contract build --locked` before `cargo test` or clippy: the factory's tests `include_bytes!` the built circle wasm.
- On Windows, set `RUSTUP_TOOLCHAIN=1.100.0-x86_64-pc-windows-gnu`. The circle and factory tests use other contracts as dev-dependencies, which hits the Windows GNU linker's "export ordinal too large"; use a local linker wrapper per command (`CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER`), never in repo config. Linux CI is unaffected.
- A 20-member circle where everyone misses a round makes 20 record calls in one `close_round`; the last round adds 20 `log_finish` calls. Fine for the 5-member testnet runs; watch transaction limits for large circles.

## Do not change without asking

- The repo and organization names, and the record guarantees in `SPEC.md` ("What this design guarantees").
