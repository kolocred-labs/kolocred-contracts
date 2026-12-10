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

One circle, from creation to the record (exercised end to end by `scripts/rotation-testnet.sh`):

1. The organizer calls `factory.create_circle(config)`. The factory checks the rules with `validate_config`, deploys a `circle` from the installed wasm with the config and the record address, and calls `record.register_circle(circle)`, all in one transaction.
2. Each member calls `circle.join(member)`, which moves one contribution of USDC into the circle as collateral. The organizer calls `start()` once everyone has joined; round 1 is due `round_secs` later.
3. Each round, members call `contribute(member)`. The circle takes the USDC and calls `record.log(circle, member, round, OnTime or Late, amount)`.
4. After the round's late period, anyone calls `close_round()`. For each member who did not pay, the circle takes up to one contribution from their collateral, adds any rest to their debt, and logs `Missed`. It withholds any debt the recipient owes, pays the rest of the pot, and records a shortfall if the pot was short.
5. After the last round, the circle hands what it withheld to members with a shortfall, sets what each member can withdraw, and calls `record.log_finish(circle, member, defaulted)` for every member. Members then call `withdraw(member)`.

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
| `circle` instance | the circle's rules, status, open round, pot, recovered amount, and one `MemberState` per member (collateral, debt, shortfall, claimable, defaulted, last round paid) | only the circle's own functions; nothing after creation can change the rules |
| `circle` persistent | the outcome of each contribution per (member, round) | `contribute` only |
| `record` persistent | registered circles, one outcome per (circle, member, round), a summary per member | registered circles append; nobody edits or deletes |

## External dependencies

| Dependency | Used for | What happens if it is down |
| --- | --- | --- |
| Stellar RPC (testnet) | reads, simulation, submission | nothing moves; a member who cannot pay before a round closes is counted as missed, and collateral covers it |
| Token (Stellar Asset Contract of the circle's asset) | collateral, contributions, payouts | the circle cannot take or pay money; the asset issuer could freeze balances, so a circle should use an asset whose issuer members trust |

## Deployment

Testnet only until the mainnet milestone. Contract ids are recorded in `deployments/testnet.json` in the contracts repo.

## Resource budgets

`contracts/circle/src/test_budget.rs` measures `close_round` on a 20-member (`MAX_MEMBERS`) circle where 10 members pay on time, 5 pay late, and 5 miss each round, and enforces the ceilings in `resource-budgets.json` in CI:

| Scenario | CPU instructions (limit) | Memory bytes (limit) | Read entries (limit) | Write entries (limit) |
| --- | --- | --- | --- | --- |
| Mid-round (`round = 2`, 5 missed + debt/shortfall) | 3,104,908 (4,500,000) | 1,223,591 (2,000,000) | 18 (25) | 13 (20) |
| Final round (`round = 20`, 5 missed + `finish` / 20× `log_finish`) | 36,193,068 (46,000,000) | 11,254,187 (15,000,000) | 50 (65) | 46 (55) |

Soroban per-transaction network limits are 100,000,000 CPU instructions, 41,943,040 bytes (40 MiB) memory, 100 read entries, and 40 write entries. Mid-round `close_round` stays well inside every limit. The final round reaches 46 write entries because `finish` calls `record.log_finish` for all 20 members in the same transaction (20 `Finished` + 20 `Summary` + 5 `Logged` + 1 circle instance), which validates the follow-up noted in `docs/DECISIONS.md` to split finishing into a separate call for 20-member circles.
