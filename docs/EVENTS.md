# Contract Events Reference

Canonical reference for every Soroban event emitted by the KoloCred contracts (`record`, `circle`, `factory`).
Verified automatically in CI by `scripts/check-events-doc.py` so event documentation cannot drift from `contracts/*/src/lib.rs`.

## `record` contract (`contracts/record/src/lib.rs`)

| Event | Topics (`#[topic]`) | Data Fields | Emitted By |
| --- | --- | --- | --- |
| `FactorySet` | _(event symbol only)_ | _(none)_ | `set_factory` |
| `CircleRegistered` | _(event symbol only)_ | _(none)_ | `register_circle` |
| `Logged` | _(event symbol only)_ | _(none)_ | `log` |
| `Finished` | _(event symbol only)_ | _(none)_ | `log_finish` |
| `AdminTransferred` | _(event symbol only)_ | _(none)_ | `transfer_admin` |
| `UpgradeProposed` | _(event symbol only)_ | _(none)_ | `propose_upgrade` |
| `UpgradeExecuted` | _(event symbol only)_ | _(none)_ | `execute_upgrade` |
| `UpgradeCancelled` | _(event symbol only)_ | _(none)_ | `cancel_upgrade` |

### Example `stellar events` decode (`record`)
```shell
stellar events --network testnet --id <RECORD_CONTRACT_ID> --start-ledger <LEDGER>
# Event FactorySet: topics=["factoryset", ...] data={...}
```

## `circle` contract (`contracts/circle/src/lib.rs`)

| Event | Topics (`#[topic]`) | Data Fields | Emitted By |
| --- | --- | --- | --- |
| `Finished` | _(event symbol only)_ | _(none)_ | `internal` |
| `Joined` | _(event symbol only)_ | _(none)_ | `join` |
| `Started` | _(event symbol only)_ | _(none)_ | `start` |
| `Contributed` | _(event symbol only)_ | _(none)_ | `contribute` |
| `Missed` | _(event symbol only)_ | _(none)_ | `close_round` |
| `Payout` | _(event symbol only)_ | _(none)_ | `close_round` |
| `Withdrawn` | _(event symbol only)_ | _(none)_ | `withdraw` |

### Example `stellar events` decode (`circle`)
```shell
stellar events --network testnet --id <CIRCLE_CONTRACT_ID> --start-ledger <LEDGER>
# Event Finished: topics=["finished", ...] data={...}
```

## `factory` contract (`contracts/factory/src/lib.rs`)

| Event | Topics (`#[topic]`) | Data Fields | Emitted By |
| --- | --- | --- | --- |
| `CircleCreated` | _(event symbol only)_ | _(none)_ | `create_circle` |
| `CircleWasmSet` | _(event symbol only)_ | _(none)_ | `set_circle_wasm` |
| `AdminTransferred` | _(event symbol only)_ | _(none)_ | `transfer_admin` |
| `UpgradeProposed` | _(event symbol only)_ | _(none)_ | `propose_upgrade` |
| `UpgradeExecuted` | _(event symbol only)_ | _(none)_ | `execute_upgrade` |
| `UpgradeCancelled` | _(event symbol only)_ | _(none)_ | `cancel_upgrade` |

### Example `stellar events` decode (`factory`)
```shell
stellar events --network testnet --id <FACTORY_CONTRACT_ID> --start-ledger <LEDGER>
# Event CircleCreated: topics=["circlecreated", ...] data={...}
```
