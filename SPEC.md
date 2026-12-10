# kolocred-contracts specification

The public surface of this repo. Change this file first, in its own commit, then the code, then the tests. Never renumber an error code or change an event's fields after a version is tagged; append instead.

The **M** column says which milestone implements each function. Everything in this file is the agreed design; anything not yet implemented is marked with its milestone.

## What this design guarantees

The savings record is the product, so it has to be trustworthy even if an operator is not:

1. **Only real circles write the record.** The `record` contract accepts entries only from circles the `factory` deployed and registered in the same transaction. No admin can authorize another writer.
2. **History is append-only.** There is no function to edit, correct or delete an entry, and each (circle, member, round) can be logged once.
3. **Every round counts, not just a score.** The record keeps on-time, late and missed contributions, the amount saved, and circles completed or defaulted, so a lender sees behaviour, not an opaque number.
4. **Running circles cannot be changed.** A `circle` has no admin and no upgrade function; its rules are fixed when it is created.
5. **Nothing personal is on chain.** Only addresses, amounts and outcomes. Names, phone numbers and consents live off chain in `kolocred-credit-api`.

## Build and versions

| Item | Version |
| --- | --- |
| Rust | 1.100.0, pinned in `rust-toolchain.toml` |
| soroban-sdk | 29.0.1 (workspace dependency) |
| Target | `wasm32v1-none` |
| Stellar CLI | 28.1.0 (`stellar contract build`) |

## Units

| Quantity | Type | Unit |
| --- | --- | --- |
| Token amounts | `i128` | the asset's smallest unit (7 decimals for Stellar assets: 1 USDC = 10,000,000) |
| Time | `u64` | seconds since the Unix epoch, from `env.ledger().timestamp()` |
| Rounds | `u32` | numbered from 1; a circle of `n` members has rounds 1 to `n` |
| Upgrade delay | `u32` | ledgers, from `env.ledger().sequence()` |

## Shared crate `kolocred-types`

| Item | Value or shape | Purpose |
| --- | --- | --- |
| `DAY_IN_LEDGERS` | 17,280 | about one day at 5-second ledgers |
| `INSTANCE_THRESHOLD` / `INSTANCE_EXTEND_TO` | 30 / 90 days in ledgers | instance storage TTL |
| `PERSISTENT_THRESHOLD` / `PERSISTENT_EXTEND_TO` | 30 / 90 days in ledgers | persistent storage TTL |
| `UPGRADE_DELAY_LEDGERS` | 34,560 (about 2 days) | time lock between proposing and executing an upgrade |
| `MIN_MEMBERS` / `MAX_MEMBERS` | 3 / 20 | members per circle |
| `MIN_ROUND_SECS` / `MAX_ROUND_SECS` | 60 seconds / 90 days | length of a round (one minute so a full rotation can be scripted on testnet; the app offers whole days) |
| `CircleConfig` | contract type, below | the fixed rules of one circle |
| `Outcome` | `OnTime`, `Late`, `Missed` | how a member's contribution for a round ended |
| `validate_config(&CircleConfig) -> Result<(), ConfigIssue>` | pure function | the one place circle rules are checked; used by `factory` and by `circle`'s constructor |
| `PendingUpgrade { wasm_hash: BytesN<32>, executable_at_ledger: u32 }` | contract type | stored by the upgrade flow of `factory` and `record` |

```text
CircleConfig {
    organizer: Address,
    asset: Address,          // Stellar Asset Contract of the token (USDC)
    contribution: i128,      // paid by each member each round; also the collateral
    members: Vec<Address>,   // payout order: members[r - 1] receives round r
    round_secs: u64,
    grace_secs: u64,         // late window after each due time; must be < round_secs
}
```

`ConfigIssue` is `TooFewMembers`, `TooManyMembers`, `DuplicateMember`, `InvalidAmount` (contribution ≤ 0, or `contribution * members` overflows `i128`) or `InvalidSchedule` (`round_secs` outside the limits, or `grace_secs >= round_secs`).

## Functions `factory` and `record` share

| Function | Auth | Errors | Event | M |
| --- | --- | --- | --- | --- |
| `admin() -> Address` | view | | | M0 |
| `transfer_admin(new_admin)` | current admin and `new_admin` | | `admin_transferred {new_admin}` | M1 |
| `propose_upgrade(wasm_hash: BytesN<32>)` | admin | | `upgrade_proposed {wasm_hash} executable_at_ledger` | M1 |
| `execute_upgrade()` | admin | `UpgradeNotProposed`, `UpgradeDelayNotElapsed` | `upgrade_executed {wasm_hash}` | M1 |
| `cancel_upgrade()` | admin | `UpgradeNotProposed` | `upgrade_cancelled {wasm_hash}` | M1 |
| `pending_upgrade() -> Option<PendingUpgrade>` | view | | | M1 |

An upgrade becomes executable `UPGRADE_DELAY_LEDGERS` after it is proposed, so anyone watching events has about two days to react. A new proposal replaces a pending one and restarts the delay. `circle` has none of these functions.

## `factory` contract: creates circles

### Storage

| Key | Storage | Value |
| --- | --- | --- |
| `Admin` | instance | `Address` |
| `CircleWasm` | instance | `BytesN<32>`, hash of the installed `circle` wasm |
| `Record` | instance | `Address` of the `record` contract |
| `CircleCount` | instance | `u32`, also the salt of the next deployment |
| `PendingUpgrade` | instance | `PendingUpgrade` |

### Functions

| Function | Auth | Errors | Event | M |
| --- | --- | --- | --- | --- |
| `__constructor(admin, circle_wasm: BytesN<32>, record: Address)` | none | | | M0 |
| `circle_wasm() -> BytesN<32>`, `record() -> Address`, `circle_count() -> u32` | view | | | M0 |
| `create_circle(config: CircleConfig) -> Address` | `config.organizer` | `TooFewMembers`, `TooManyMembers`, `DuplicateMember`, `InvalidAmount`, `InvalidSchedule` | `circle_created {circle, organizer} members, contribution, round_secs` | M1 |
| `set_circle_wasm(circle_wasm: BytesN<32>)` | admin | | `circle_wasm_set {circle_wasm}` | M1 |

`create_circle` validates the config, deploys a `circle` from `CircleWasm` with salt `CircleCount`, passes it the config and the record address, then calls `record.register_circle(circle)` in the same transaction. Changing `CircleWasm` only affects circles created afterwards.

### Errors (`FactoryError`)

| Code | Name |
| --- | --- |
| 1 | `TooFewMembers` |
| 2 | `TooManyMembers` |
| 3 | `DuplicateMember` |
| 4 | `InvalidAmount` |
| 5 | `InvalidSchedule` |
| 6 | `UpgradeNotProposed` |
| 7 | `UpgradeDelayNotElapsed` |

## `circle` contract: one savings circle

Created only by the factory. Members join by paying collateral equal to one contribution; once everyone has joined, the organizer starts it, and each round one member receives the pot.

### Schedule

With `start` the time of `start()`, round `r` is:

- **due** at `due_at(r) = start + r * round_secs`; a contribution at or before this time is on time;
- **late** after the due time up to `closes_at(r) = due_at(r) + grace_secs`;
- **closed** after `closes_at(r)`: `close_round()` can then run, and no more contributions are taken for round `r`.

Because `grace_secs < round_secs`, round `r` closes before round `r + 1` is due.

### Storage

| Key | Storage | Value |
| --- | --- | --- |
| `Config` | instance | `CircleConfig` |
| `Record` | instance | `Address` |
| `Status` | instance | `Status`: `Forming`, `Active` or `Finished` |
| `StartedAt` | instance | `u64`, set by `start()` |
| `Round` | instance | `u32`, the open round; 0 before start |
| `Pot` | instance | `i128`, collected for the open round |
| `Recovered` | instance | `i128`, withheld from defaulted members' payouts, owed to members who received a short pot |
| `JoinedCount` | instance | `u32` |
| `Members` | instance | `Map<Address, MemberState>`, one entry per member who joined |
| `Paid(Address, u32)` | persistent | `Outcome` of a contribution, for (member, round); written by `contribute` |

```text
MemberState {
    collateral: i128,   // left of the member's collateral
    debt: i128,         // missed contributions collateral did not cover
    shortfall: i128,    // how much less than a full pot the member received
    claimable: i128,    // set when the circle finishes, paid by withdraw
    defaulted: bool,    // true once the member has had any debt
    paid_round: u32,    // last round the member paid; 0 if none
}
```

Keeping every member's state in one instance entry means `close_round` reads and writes one entry for the circle itself, whatever the number of members. Only the calls to `record` grow with the number of members who missed.

### Functions

| Function | Auth | Errors | Event | M |
| --- | --- | --- | --- | --- |
| `__constructor(config: CircleConfig, record: Address)` | none | `InvalidConfig` (`validate_config` fails) | | M0 |
| `config() -> CircleConfig`, `record() -> Address`, `status() -> Status`, `round() -> u32` | view | | | M0 |
| `join(member)` | member | `NotInvited`, `AlreadyJoined`, `AlreadyStarted` | `joined {member} collateral` | M1 |
| `start()` | organizer | `NotAllJoined`, `AlreadyStarted` | `started started_at, round_secs` | M1 |
| `contribute(member)` | member | `NotMember`, `NotStarted`, `AlreadyPaidThisRound`, `RoundClosed`, `CircleFinished` | `contributed {member, round} on_time: bool` | M1 |
| `close_round()` | anyone | `NotStarted`, `RoundNotOver`, `CircleFinished` | `missed {member, round} from_collateral, debt` for each non-payer, then `payout {recipient, round} amount, withheld`; after the last round `finished` recovered | M1 |
| `withdraw(member)` | member | `CircleNotFinished`, `NothingToWithdraw` | `withdrawn {member} amount` | M1 |
| `members() -> Vec<Address>` (payout order), `started_at() -> Option<u64>`, `pot() -> i128`, `recovered() -> i128`, `member(member) -> Option<MemberState>`, `paid(member, round) -> Option<Outcome>`, `recipient(round) -> Option<Address>`, `due_at(round) -> Option<u64>`, `closes_at(round) -> Option<u64>` | view | | | M1 |

Rules:

- `join` transfers `contribution` from the member as collateral. `start` needs every member joined.
- `contribute` transfers `contribution` into the pot and logs `OnTime` or `Late` to the record for (member, round).
- `close_round` for the open round `r`, after `closes_at(r)`:
  1. For each member who did not pay: log `Missed`; take up to `contribution` from their collateral into the pot; any part not covered is added to their `Debt`.
  2. The recipient is `members[r - 1]`. If the recipient has `Debt`, up to the whole pot is withheld to pay it down and added to `Recovered`. The rest is transferred to the recipient. If the pot was less than `contribution * members`, the difference is added to the recipient's `Shortfall`.
  3. Moves to round `r + 1`, or, after the last round, finishes the circle.
- When the circle finishes: `Recovered` is assigned to members with a `Shortfall` until it runs out, first to members who never defaulted, then to the others, each group in payout order; each member's `Claimable` is their remaining collateral plus that compensation. A member is logged to the record as having completed the circle, or as defaulted if they ever had `Debt` (`defaulted`), even if it was later recovered. `Recovered` can never exceed the sum of shortfalls, because every unit of debt made one pot short by the same amount.
- `withdraw` transfers `Claimable` once.
- Conservation: everything paid in (collateral and contributions) equals everything paid out (payouts and withdrawals) when every member has withdrawn. Tests check this on every scenario.

### Errors (`CircleError`)

| Code | Name |
| --- | --- |
| 1 | `InvalidConfig` |
| 2 | `NotInvited` |
| 3 | `AlreadyJoined` |
| 4 | `AlreadyStarted` |
| 5 | `NotAllJoined` |
| 6 | `NotMember` |
| 7 | `NotStarted` |
| 8 | `AlreadyPaidThisRound` |
| 9 | `RoundClosed` |
| 10 | `RoundNotOver` |
| 11 | `CircleFinished` |
| 12 | `CircleNotFinished` |
| 13 | `NothingToWithdraw` |

## `record` contract: the savings record

The append-only history lenders rely on.

### Storage

| Key | Storage | Value |
| --- | --- | --- |
| `Admin` | instance | `Address` |
| `Factory` | instance | `Address`, set once |
| `PendingUpgrade` | instance | `PendingUpgrade` |
| `Circle(Address)` | persistent | `bool`, registered by the factory |
| `Logged(Address, Address, u32)` | persistent | `Outcome`, for (circle, member, round) |
| `Finished(Address, Address)` | persistent | `bool` defaulted, for (circle, member) |
| `Summary(Address)` | persistent | `Summary` of a member |
| `CircleEntry(Address, Address)` | persistent | `CircleEntry` for `(circle, member)` |
| `MemberCircleCount(Address)` | persistent | `u32`, number of finished circles logged for `member` |
| `MemberCirclePage(Address, u32)` | persistent | `Vec<Address>`, fixed-size page (`CIRCLE_PAGE_SIZE = 20`) of finished circles for `(member, page)` |

```text
Summary {
    on_time: u32,
    late: u32,
    missed: u32,
    saved: i128,              // total contributed on time or late
    circles_completed: u32,
    circles_defaulted: u32,
}
```

```text
CircleEntry {
    circle: Address,
    members: u32,             // size of the circle
    contribution: i128,       // per-round contribution in the asset's smallest unit
    asset: Address,           // Stellar Asset Contract of the circle's asset
    defaulted: bool,          // true if the member ever had debt in this circle
}
```

### Functions

| Function | Auth | Errors | Event | M |
| --- | --- | --- | --- | --- |
| `__constructor(admin)` | none | | | M0 |
| `factory() -> Option<Address>` | view | | | M0 |
| `set_factory(factory)` | admin | `FactoryAlreadySet` | `factory_set {factory}` | M1 |
| `register_circle(circle)` | the factory | `FactoryNotSet`, `CircleExists` | `circle_registered {circle}` | M1 |
| `log(circle, member, round, outcome: Outcome, amount: i128)` | `circle` | `NotCircle`, `AlreadyLogged` | `logged {member, circle} round, outcome, amount` | M1 |
| `log_finish(circle, member, members: u32, contribution: i128, asset: Address, defaulted: bool)` | `circle` | `NotCircle`, `AlreadyLogged` | `finished {member, circle} defaulted` | M1 |
| `summary(member) -> Summary`, `circles(member, start, limit) -> Vec<Address>`, `circle_entry(circle, member) -> Option<CircleEntry>`, `is_circle(circle) -> bool`, `outcome(circle, member, round) -> Option<Outcome>` | view | | | M1 |

Rules:

- `set_factory` can run once; the factory is then fixed. `register_circle` is authorized by `require_auth()` on the stored factory, which only the factory contract itself can satisfy.
- `log` and `log_finish` require `circle.require_auth()` and a registered circle. Each (circle, member, round) and each (circle, member) finish is accepted once.
- There is no function that edits or deletes an entry, including for the admin. The admin can only transfer admin and upgrade, behind the time lock.

### Errors (`RecordError`)

| Code | Name |
| --- | --- |
| 1 | `FactoryAlreadySet` |
| 2 | `FactoryNotSet` |
| 3 | `CircleExists` |
| 4 | `NotCircle` |
| 5 | `AlreadyLogged` |
| 6 | `UpgradeNotProposed` |
| 7 | `UpgradeDelayNotElapsed` |

## Events

Every event is a `#[contractevent]`: the first topic is the event name in snake case (for example `logged`), followed by the fields marked as topics, shown in braces in the tables above. The other fields form the event data as a map keyed by field name, for example `logged` has topics `["logged", member, circle]` and data `{ round, outcome, amount }`. `Outcome` is encoded as a one-element vector holding its name (`["OnTime"]`, `["Late"]` or `["Missed"]`).

## Deployment order

1. `record` with the admin.
2. Install the `circle` wasm and note its hash.
3. `factory` with the admin, the circle wasm hash and the record address.
4. `record.set_factory(factory)`.

`scripts/deploy-testnet.sh` (M1) does this and writes the ids to `deployments/testnet.json`.
