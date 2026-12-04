# Architecture: kolocred-contracts

How this repo fits into KoloCred and how it is built inside. Update it in the same pull request as any change that adds a component, a dependency between repos, or a trust boundary.

## The project as a whole

```mermaid
flowchart LR
  Members[Member wallets] -->|join / contribute| Circle
  Organizer -->|create / start| Factory
  Factory -->|deploys| Circle
  Circle -->|record| Ledger[record contract]
  CreditAPI[credit-api] -->|reads events + records| Ledger
  Lender -->|consented query| CreditAPI
  App[kolocred-app] --> Factory
  App --> Circle
```

| Repo | What it is |
| --- | --- |
| [`kolocred-contracts`](https://github.com/kolocred-labs/kolocred-contracts) | Soroban smart contracts (Rust) |
| [`kolocred-app`](https://github.com/kolocred-labs/kolocred-app) | Mobile app (React Native, Expo) |
| [`kolocred-credit-api`](https://github.com/kolocred-labs/kolocred-credit-api) | TypeScript service (Fastify, PostgreSQL) |

This repo: **kolocred-contracts** (Soroban smart contracts (Rust)).

## Inside this repo

| Component | Path | Responsibility |
| --- | --- | --- |
| `kolocred-types` | `crates/types` | TTL and upgrade constants, member and round limits, `CircleConfig`, `Outcome`, and `validate_config`, the only place circle rules are checked |
| `factory` | `contracts/factory` | Validates a `CircleConfig`, deploys a `circle` from the installed wasm hash, registers it with `record` in the same transaction; admin can change the wasm for future circles and upgrade itself behind a time lock |
| `circle` | `contracts/circle` | One circle's whole life: joining with collateral, start, contributions, closing rounds, missed payments from collateral, debts, payouts, finishing and withdrawals; no admin, no upgrade |
| `record` | `contracts/record` | Append-only history per (circle, member, round) and a `Summary` per member; accepts writes only from registered circles |

## Data flow

Filled in at M1: step by step for the main flow, naming which component does each step.

## Trust boundaries

| Boundary | What crosses it | How it is checked |
| --- | --- | --- |
| User wallet to contract | signed invocation | `require_auth` on the acting address (member, organizer or admin) |
| `factory` to `record` | `register_circle(circle)` | `require_auth()` on the factory address stored once in `record`; only the factory contract itself can satisfy it |
| `circle` to `record` | `log` and `log_finish` | `circle.require_auth()` plus the circle must be registered; each entry accepted once |
| `circle` to token | contribution, collateral and payout transfers | the Stellar Asset Contract checks the member's authorization; the circle tracks every amount internally |
| Admin to `factory` / `record` | wasm hash, admin transfer, upgrades | admin auth; upgrades wait `UPGRADE_DELAY_LEDGERS` (about two days) after being proposed, in public events |

## State

| Where | What is stored | Who can change it |
| --- | --- | --- |
| `factory` instance | admin, circle wasm hash, record address, circle count | admin (wasm hash, admin, upgrade); `create_circle` increments the count |
| `circle` instance | the circle's rules, status, open round, pot, recovered amount | only the circle's own functions; nothing after creation can change the rules |
| `circle` persistent | per member: joined, collateral, debt, shortfall, outcome per round, claimable | the circle's functions, following `SPEC.md` |
| `record` persistent | registered circles, one outcome per (circle, member, round), a summary per member | registered circles append; nobody edits or deletes |

## External dependencies

| Dependency | Used for | What happens if it is down |
| --- | --- | --- |
| Stellar RPC (testnet) | reads, simulation, submission | to be filled in at M1 |

## Deployment

Testnet only until the mainnet milestone. Contract ids are recorded in `deployments/testnet.json` in the contracts repo.
