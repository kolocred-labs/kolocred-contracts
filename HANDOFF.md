# Handoff

The state of this repo for whoever works on it next, human or agent. Rewrite this file at the end of every working session; do not append a diary. Keep it under one screen.

Last updated: 2026-12-08

## Status

Owner accounts: the GitHub organization `kolocred-labs` has two owners, **OTimileyin** and **Pafekzy**. Work done by agents for OTimileyin is committed as `OTimileyin <279148355+OTimileyin@users.noreply.github.com>`; Pafekzy commits his own work under his own account. No AI co-author lines; merges are done locally (`docs/standards/11-wave-launch.md`, Part A).

M1 is done: `record`, `circle` and `factory` implement everything in `SPEC.md`, with 51 tests including the scenario tests, and they are deployed on testnet (`deployments/testnet.json`). `scripts/rotation-testnet.sh` plays a full five-member circle on testnet.

Launch (M4, `docs/standards/11-wave-launch.md` Part B): drips-wave-readiness READY, 100% (one warning: deploy transaction hashes are linked through the deployer's explorer page rather than listed). Threat model: [`docs/THREAT_MODEL.md`](https://github.com/kolocred-labs/kolocred-contracts/blob/main/docs/THREAT_MODEL.md). Application answers: `wave-orgs/kolocred/drips-application-answers.txt` (beside the repos). Live app: https://kolocred-app.vercel.app. The owner applies at drips.network/wave; agents never submit.

## Done in the last session

- `docs/THREAT_MODEL.md`: assets, actors, trust assumptions, every known attack with its mitigation and open problem.
- 11 Wave issues (#1-#11), each linked from the threat model where it closes an open problem.
- SECURITY.md and README link the threat model; README status and deployment table updated; package metadata and `.env.example` for the scripts.
- README now carries the organization logo and a factual link to the owner's public Stellar Quest education NFT profile.

## In progress

- Nothing uncommitted.

## Next step

Repo upkeep, spread out so the history grows steadily: security checks (Dependabot, dependency review, ClamAV scan) were added on 2026-12-17. Week of 2026-12-21: add a release workflow and tag `v0.1.0` (branch `chore/release-workflow`). Week of 2026-12-28: add `roadmap.md` (branch `docs/roadmap`). The release branch is prepared locally; before tagging, rename `## [Unreleased]` in CHANGELOG.md to `## [0.1.0] - <date>`, because the release workflow takes its notes from that section. The roadmap is written that week from the open issues.

1. The owner applies the three repos to Stellar Wave with the answers file.
2. Review and merge contributors' pull requests locally with `--no-ff`; keep `docs/THREAT_MODEL.md` current as issues close.

## Open questions

- Testnet asset: the deployer's test USDC is used now; switch to Circle's testnet USDC only if the owners want it.

## Things that will bite you

- Savings circles are already well covered in Drips Wave (Ajosave, OpenAjo, CircleUp, Moistello, EsuStellar and others). KoloCred stands out on the trustworthy record and consented lender access; keep the guarantees in `SPEC.md` intact.
- Run `stellar contract build --locked` before `cargo test` or clippy: the factory's tests `include_bytes!` the built circle wasm.
- On Windows, set `RUSTUP_TOOLCHAIN=1.100.0-x86_64-pc-windows-gnu`. The circle and factory tests use other contracts as dev-dependencies, which hits the Windows GNU linker's "export ordinal too large"; use a local linker wrapper per command (`CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER`), never in repo config. Linux CI is unaffected.
- A 20-member circle where everyone misses a round makes 20 record calls in one `close_round`; the last round adds 20 `log_finish` calls. Fine for the 5-member testnet runs; watch transaction limits for large circles.

## Do not change without asking

- The repo and organization names, and the record guarantees in `SPEC.md` ("What this design guarantees").
