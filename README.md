# kolocred-contracts

Soroban smart contracts for **KoloCred**: rotating savings circles (Ajo, Esusu, chama, tontine) whose contributions become a savings record that lenders can trust.

<p align="center">
  <img src="https://raw.githubusercontent.com/kolocred-labs/.github/main/brand/kolocred-labs-logo.svg" alt="KoloCred Labs logo" width="180" />
</p>

## Owner's Stellar education profile

[Pafekzy's public Stellar Quest education NFT profile](https://quest.stellar.org/profile/1287193992890683463) is included as an external education reference for this Stellar project. Verify any NFT or education details on the linked page; this link does not imply an endorsement, audit, or additional credential.

Members of a circle contribute a fixed USDC amount each round, and one member receives the pot each round in a fixed order. Every contribution, on time, late or missed, is written to an append-only record. With the member's consent, a lender can read that record through [`kolocred-credit-api`](https://github.com/kolocred-labs/kolocred-credit-api) as evidence of reliability.

## Why this record can be trusted

- **Only real circles write it.** The `record` contract accepts entries only from circles the `factory` deployed and registered in the same transaction. No admin can add another writer.
- **History is append-only.** No function edits, corrects or deletes an entry, the admin's included.
- **Behaviour, not a score.** The record keeps on-time, late and missed rounds, the amount saved and circles completed or defaulted.
- **Running circles cannot change.** A `circle` has no admin and no upgrade path.
- **Nothing personal on chain.** Addresses, amounts and outcomes only.

## Contracts

```mermaid
flowchart LR
  Organizer -->|create_circle| Factory[factory]
  Factory -->|deploys| Circle[circle]
  Factory -->|register_circle| Record[record]
  Members[Member wallets] -->|join / contribute| Circle
  Circle -->|log outcomes| Record
  CreditAPI[kolocred-credit-api] -->|reads events| Record
```

| Contract | Path | What it does |
| --- | --- | --- |
| `factory` | [`contracts/factory`](contracts/factory) | Checks a circle's rules, deploys it and registers it with the record |
| `circle` | [`contracts/circle`](contracts/circle) | One circle: collateral, rounds, contributions, payouts, missed payments and defaults |
| `record` | [`contracts/record`](contracts/record) | The append-only savings record and each member's summary |
| `kolocred-types` | [`crates/types`](crates/types) | Shared constants and `validate_config`, the one place circle rules are checked |

The full interface (functions, storage, errors, events and the payout rules) is in [`SPEC.md`](SPEC.md).

## Status

| Milestone | State |
| --- | --- |
| M0 bootstrap: spec, workspace, constructors, CI | done |
| M1 contracts: full rotation, late, missed and default, testnet deploy | done |
| M2 credit API ([`kolocred-credit-api`](https://github.com/kolocred-labs/kolocred-credit-api)) | in progress |
| M3 member app ([`kolocred-app`](https://github.com/kolocred-labs/kolocred-app), live at [kolocred-app.vercel.app](https://kolocred-app.vercel.app)) | done |
| M4 Wave-ready: [threat model](docs/THREAT_MODEL.md), [Wave issues](https://github.com/kolocred-labs/kolocred-contracts/issues?q=is%3Aissue+label%3Awave) | in progress |

## On testnet

| Contract | Id |
| --- | --- |
| `factory` | [`CA37VE4V7LTGVBLEI3C4E2VXSVWGHAHOY3F3IJD6TQYP6ATXHOK6HVDG`](https://stellar.expert/explorer/testnet/contract/CA37VE4V7LTGVBLEI3C4E2VXSVWGHAHOY3F3IJD6TQYP6ATXHOK6HVDG) |
| `record` | [`CAI2VB76BII74XDNHOM7JC6BKRFJ5C24VL7H66F5BGB7NXF7RTL4PNP4`](https://stellar.expert/explorer/testnet/contract/CAI2VB76BII74XDNHOM7JC6BKRFJ5C24VL7H66F5BGB7NXF7RTL4PNP4) |
| deployer and admin (`kolocred-admin`), every deploy transaction listed on its page | [`GDGKPUX5…U5UX3`](https://stellar.expert/explorer/testnet/account/GDGKPUX5ABWY7DGIIXCASCJQRTXUNYRDPVHDNOZQZOB2NTJIFQ3U5UX3) |
| `circle` code (wasm hash) | `11c7338273df75547d619a16dd7dad04eb39b145570a244d97ff977f3b82d16e` |
| test USDC | [`CDHXM2FTQSNWBJVL2J4MX357Z72RVRLZI5JMVQPSYGVH3IAV5KKDP2ZU`](https://stellar.expert/explorer/testnet/contract/CDHXM2FTQSNWBJVL2J4MX357Z72RVRLZI5JMVQPSYGVH3IAV5KKDP2ZU) |

Deployed on 2026-12-04. All ids are in [`deployments/testnet.json`](deployments/testnet.json). To deploy your own copy, run `scripts/deploy-testnet.sh`; to play a full five-member circle against it with three-minute rounds (one late payment and one miss covered by collateral), run `scripts/rotation-testnet.sh`.

A run on 2026-12-04 left this circle on testnet: [`CCB7D4SH…II4KB`](https://stellar.expert/explorer/testnet/contract/CCB7D4SH5I7246G3VIZSMXEQ5WNSOFYXLDUWFDRW62DR2W2TSSKII4KB). Afterwards the record showed five rounds on time for three members, four on time and one late for the fifth, and four on time and one missed for the fourth; all five completed the circle.

Not audited. Testnet only; do not use with real funds. See [`HANDOFF.md`](HANDOFF.md) for the current state and the next step.

## Quick start

Requirements: [Rust via rustup](https://rustup.rs) and the [Stellar CLI](https://developers.stellar.org/docs/tools/cli) 28.1.0. `rust-toolchain.toml` makes rustup install Rust 1.100.0 with the `wasm32v1-none` target on first use.

```bash
git clone https://github.com/kolocred-labs/kolocred-contracts.git
cd kolocred-contracts
stellar contract build --locked     # wasm in target/wasm32v1-none/release/ (needed by the tests)
cargo test                          # unit and scenario tests for every crate
cargo clippy --all-targets -- -D warnings
python3 scripts/check-wasm-sizes.py # compare with size-budgets.json
```

On Windows without the Visual Studio C++ build tools, use the GNU toolchain for the same Rust version:

```powershell
rustup toolchain install 1.100.0-x86_64-pc-windows-gnu --target wasm32v1-none --component rustfmt --component clippy
$env:RUSTUP_TOOLCHAIN = "1.100.0-x86_64-pc-windows-gnu"
```

## Storage archival and restore

Persistent entries in `record` (such as a member's `Summary`) live for 90 days (`PERSISTENT_EXTEND_TO`) after their last write. If a member stops saving for longer than 90 days, Soroban archives the entry—it is **not** deleted, and no history is lost, but reads will miss it until it is restored.

- **Keep a record alive:** anyone can call `record.extend(member)` without authorization to extend `Summary(member)` back to 90 days without changing any value.
- **Restore an archived entry:** use the Stellar CLI:

```bash
stellar contract restore \
  --id <RECORD_CONTRACT_ID> \
  --source-account <ACCOUNT> \
  --network testnet \
  --durability persistent \
  --key <KEY_XDR>
```

## Contributing

Read [`CONTRIBUTING.md`](CONTRIBUTING.md) and [`AGENTS.md`](AGENTS.md). Change `SPEC.md` first, in its own commit, then the code and tests. Report security problems privately through the Security tab ([`SECURITY.md`](SECURITY.md)); known attacks and open problems are in the [threat model](docs/THREAT_MODEL.md).

## Documents

| Document | What it holds |
| --- | --- |
| [`docs/PRD.md`](docs/PRD.md) | What the product must do and for whom |
| [`docs/PROJECT_PLAN.md`](docs/PROJECT_PLAN.md) | Every repo, milestones and starter issues |
| [`SPEC.md`](SPEC.md) | This repo's specification |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | Components, trust boundaries and state |
| [`docs/DECISIONS.md`](docs/DECISIONS.md) | Dated decisions |
| [`docs/standards/`](docs/standards/) | Engineering standards shared by every KoloCred repo |

## Other KoloCred repos

- [`kolocred-app`](https://github.com/kolocred-labs/kolocred-app): mobile app for members and organizers (React Native, Expo)
- [`kolocred-credit-api`](https://github.com/kolocred-labs/kolocred-credit-api): indexes the record and serves it to lenders with the member's consent (TypeScript, Fastify, PostgreSQL)

## Licence

[Apache-2.0](LICENSE).
