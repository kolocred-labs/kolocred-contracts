# Multisig Admin Operations

Before mainnet, the admin of both `record` and `factory` must be a Stellar multisig account rather than a single key (see [`docs/THREAT_MODEL.md`](THREAT_MODEL.md#admin-upgrades-the-record-to-rewrite-history)). A `circle` contract has no admin and no upgrade path.

This guide walks through:

1. Creating a **2-of-3** Stellar multisig account with the `stellar` CLI (v28+).
2. Transferring admin of `record` and `factory` to that multisig account.
3. Proposing, cancelling, and executing upgrades (and updating `set_circle_wasm`) with 2-of-3 approval.

For an automated end-to-end testnet rehearsal, run [`scripts/multisig-admin-testnet.sh`](../scripts/multisig-admin-testnet.sh).

## Prerequisites

- [Stellar CLI](https://developers.stellar.org/docs/tools/cli) v28.1.0+
- A deployed `record` and `factory` (ids in `deployments/testnet.json` on testnet)
- On **mainnet**: generate each signer key on an independent hardware wallet or operator machine and never store two signer keys on the same host. Ensure the multisig account holds enough XLM to cover the base reserve (1 XLM for the account + 0.5 XLM per additional signer = 2.5 XLM minimum; 10+ XLM recommended for fees).

## 1. Create a 2-of-3 Stellar multisig account

Generate the multisig account and three independent signer keys. On testnet, `--fund` uses Friendbot; on mainnet, fund the multisig account manually.

```bash
NETWORK=testnet

stellar keys generate kolocred-multisig-admin --network "$NETWORK" --fund
stellar keys generate kolocred-signer-1 --network "$NETWORK" --fund
stellar keys generate kolocred-signer-2 --network "$NETWORK" --fund
stellar keys generate kolocred-signer-3 --network "$NETWORK" --fund

MULTISIG="$(stellar keys address kolocred-multisig-admin)"
S1="$(stellar keys address kolocred-signer-1)"
S2="$(stellar keys address kolocred-signer-2)"
S3="$(stellar keys address kolocred-signer-3)"
```

Add the three signers with weight `1` each, and on the final `set-options` transaction set `master-weight 0` and all thresholds (`low`, `med`, `high`) to `2`. Setting `master-weight 0` last ensures the master key remains authorized while adding the first two signers, then atomically locks the account to 2-of-3:

```bash
# Add signer 1 (weight 1)
stellar tx new set-options \
  --source-account kolocred-multisig-admin \
  --network "$NETWORK" \
  --signer "$S1" --signer-weight 1

# Add signer 2 (weight 1)
stellar tx new set-options \
  --source-account kolocred-multisig-admin \
  --network "$NETWORK" \
  --signer "$S2" --signer-weight 1

# Add signer 3 (weight 1), disable master key, and require 2-of-3 for all operations
stellar tx new set-options \
  --source-account kolocred-multisig-admin \
  --network "$NETWORK" \
  --signer "$S3" --signer-weight 1 \
  --master-weight 0 \
  --low-threshold 2 \
  --med-threshold 2 \
  --high-threshold 2
```

Verify the resulting signers and thresholds on Horizon:

```bash
curl -s "https://horizon-testnet.stellar.org/accounts/${MULTISIG}" | jq '{thresholds, signers}'
```

Expected result:
- `thresholds`: `{"low_threshold": 2, "med_threshold": 2, "high_threshold": 2}`
- `signers`: master key with `weight: 0`, and `S1`, `S2`, `S3` each with `weight: 1`.

## 2. Transfer `record` and `factory` admin to the multisig account

`transfer_admin(new_admin)` on both `record` and `factory` calls `admin.require_auth()` **and** `new_admin.require_auth()`. Both the current single-key admin and the new 2-of-3 multisig account must authorize the invocation.

Build the unsigned transaction with `--build-only`, sign with the old admin plus two of the three multisig signers, and submit:

```bash
RECORD_ID="$(jq -r '.record' deployments/testnet.json)"
FACTORY_ID="$(jq -r '.factory' deployments/testnet.json)"
OLD_ADMIN="kolocred-admin"

# --- record.transfer_admin ---
XDR="$(stellar contract invoke \
  --id "$RECORD_ID" \
  --source-account "$OLD_ADMIN" \
  --network "$NETWORK" \
  --build-only \
  -- transfer_admin --new_admin "$MULTISIG")"

XDR="$(echo "$XDR" | stellar tx sign --sign-with-key "$OLD_ADMIN" --network "$NETWORK")"
XDR="$(echo "$XDR" | stellar tx sign --sign-with-key kolocred-signer-1 --network "$NETWORK")"
XDR="$(echo "$XDR" | stellar tx sign --sign-with-key kolocred-signer-2 --network "$NETWORK")"
echo "$XDR" | stellar tx send --network "$NETWORK"

# --- factory.transfer_admin ---
XDR="$(stellar contract invoke \
  --id "$FACTORY_ID" \
  --source-account "$OLD_ADMIN" \
  --network "$NETWORK" \
  --build-only \
  -- transfer_admin --new_admin "$MULTISIG")"

XDR="$(echo "$XDR" | stellar tx sign --sign-with-key "$OLD_ADMIN" --network "$NETWORK")"
XDR="$(echo "$XDR" | stellar tx sign --sign-with-key kolocred-signer-1 --network "$NETWORK")"
XDR="$(echo "$XDR" | stellar tx sign --sign-with-key kolocred-signer-2 --network "$NETWORK")"
echo "$XDR" | stellar tx send --network "$NETWORK"
```

Confirm both contracts now report `$MULTISIG` as admin:

```bash
stellar contract invoke --id "$RECORD_ID"  --source-account kolocred-signer-1 --network "$NETWORK" -- admin
stellar contract invoke --id "$FACTORY_ID" --source-account kolocred-signer-1 --network "$NETWORK" -- admin
```

## 3. Propose, verify, and execute an upgrade with 2-of-3

Upgrades on `record` and `factory` follow a two-step time-locked flow (`UPGRADE_DELAY_LEDGERS` = 34,560 ledgers, ~2 days):

### Upload the new Wasm

Anyone can upload Wasm bytecode (uploading does not change any contract state):

```bash
NEW_WASM_HASH="$(stellar contract upload \
  --wasm target/wasm32v1-none/release/kolocred_record.wasm \
  --source-account kolocred-signer-1 \
  --network "$NETWORK")"
```

### Propose the upgrade (requires 2-of-3)

Build the transaction with `--source-account "$MULTISIG"` and `--build-only`:

```bash
XDR="$(stellar contract invoke \
  --id "$RECORD_ID" \
  --source-account "$MULTISIG" \
  --network "$NETWORK" \
  --build-only \
  -- propose_upgrade --wasm_hash "$NEW_WASM_HASH")"
```

If only one signer signs (`weight 1 < med_threshold 2`), Stellar rejects the transaction with `tx_bad_auth`:

```bash
# Fails as expected (insufficient signature weight):
echo "$XDR" | stellar tx sign --sign-with-key kolocred-signer-1 --network "$NETWORK" \
  | stellar tx send --network "$NETWORK"
```

Sign with two of the three signers and submit:

```bash
SIGNED_1="$(echo "$XDR" | stellar tx sign --sign-with-key kolocred-signer-1 --network "$NETWORK")"
SIGNED_2="$(echo "$SIGNED_1" | stellar tx sign --sign-with-key kolocred-signer-2 --network "$NETWORK")"
echo "$SIGNED_2" | stellar tx send --network "$NETWORK"
```

Check the pending proposal and its `executable_at_ledger`:

```bash
stellar contract invoke --id "$RECORD_ID" --source-account kolocred-signer-1 --network "$NETWORK" -- pending_upgrade
```

### Execute or cancel the upgrade (requires 2-of-3)

Once the ledger sequence reaches `executable_at_ledger` (~2 days later), execute the upgrade with 2-of-3:

```bash
XDR="$(stellar contract invoke \
  --id "$RECORD_ID" \
  --source-account "$MULTISIG" \
  --network "$NETWORK" \
  --build-only \
  -- execute_upgrade)"

XDR="$(echo "$XDR" | stellar tx sign --sign-with-key kolocred-signer-1 --network "$NETWORK")"
XDR="$(echo "$XDR" | stellar tx sign --sign-with-key kolocred-signer-2 --network "$NETWORK")"
echo "$XDR" | stellar tx send --network "$NETWORK"
```

To abort a pending proposal before execution, replace `execute_upgrade` with `cancel_upgrade` in the exact same 2-of-3 signing flow. Updating `factory.set_circle_wasm --circle_wasm <HASH>` uses the same `--source-account "$MULTISIG" --build-only` -> 2-of-3 `stellar tx sign` -> `stellar tx send` pattern.

## Security checklist

- Never reuse the old single-key `kolocred-admin` as one of the mainnet multisig signers.
- Confirm `master_weight == 0` and `low == med == high == 2` before transferring admin.
- Verify the proposed `wasm_hash` independently (reproducible `stellar contract build --locked`) before co-signing `propose_upgrade` or `execute_upgrade`.
- Monitor `upgrade_proposed` and `admin_transferred` events during the 2-day time lock.
