#!/usr/bin/env bash
# End-to-end testnet rehearsal for running `record` and `factory` under a
# 2-of-3 Stellar multisig admin account (see docs/ADMIN.md).
#
# Steps performed on testnet:
#   1. Ensures a fresh or existing testnet deployment (deployments/testnet.json).
#   2. Generates 3 signer keys and a multisig account, then configures 2-of-3
#      thresholds (low=2, med=2, high=2, master_weight=0, 3 signers weight=1).
#   3. Transfers admin of both `record` and `factory` to the multisig account
#      (signed by old admin + 2 of the 3 multisig signers) and verifies `admin`.
#   4. Proves that a single signer CANNOT call `record.propose_upgrade`.
#   5. Proves that 2 of the 3 signers CAN call `record.propose_upgrade`,
#      verifies `pending_upgrade`, and cancels the test proposal with 2-of-3.
#
# Needs the Stellar CLI (stellar 28+), python3, curl and network access.
# Testnet only.
#
# Environment (all optional):
#   STELLAR_NETWORK   network name from the CLI config       (default: testnet)
#   ADMIN             current single-key admin identity      (default: kolocred-admin)
#   DEPLOY_FRESH      set to 1 to run deploy-testnet.sh      (default: 0)
set -euo pipefail

cd "$(dirname "$0")/.."

NETWORK="${STELLAR_NETWORK:-testnet}"
ADMIN="${ADMIN:-kolocred-admin}"
DEPLOY_FRESH="${DEPLOY_FRESH:-0}"
DEPLOYMENT="deployments/${NETWORK}.json"
EXPLORER="https://stellar.expert/explorer/${NETWORK}"
RUN_ID="$(date -u +%Y%m%d%H%M%S)"

MULTISIG="kolocred-multisig-${RUN_ID}"
SIGNER_1="kolocred-signer1-${RUN_ID}"
SIGNER_2="kolocred-signer2-${RUN_ID}"
SIGNER_3="kolocred-signer3-${RUN_ID}"

if [ "$NETWORK" = "mainnet" ] || [ "$NETWORK" = "pubnet" ]; then
  echo "error: this script is for test networks only" >&2
  exit 1
fi

if ! command -v stellar >/dev/null 2>&1; then
  echo "error: stellar CLI (v28+) is required; see https://developers.stellar.org/docs/tools/cli" >&2
  exit 1
fi

log() { printf '\n==> %s\n' "$*" >&2; }

if [ "$DEPLOY_FRESH" = "1" ] || [ ! -f "$DEPLOYMENT" ]; then
  log "deploying fresh testnet contracts via scripts/deploy-testnet.sh"
  STELLAR_NETWORK="$NETWORK" ADMIN="$ADMIN" bash scripts/deploy-testnet.sh
fi

json() { python3 -c "import json,sys; print(json.load(open(sys.argv[1]))$1)" "$DEPLOYMENT"; }
RECORD_ID="$(json "['record']")"
FACTORY_ID="$(json "['factory']")"
CIRCLE_WASM="$(json "['circle_wasm']")"

identity() {
  if ! stellar keys address "$1" >/dev/null 2>&1; then
    stellar keys generate "$1" --network "$NETWORK" --fund >/dev/null
  fi
  stellar keys address "$1"
}

# Build, co-sign with listed keys, and submit a Soroban contract invocation.
# Usage: invoke_multisig <source_account> <contract_id> <comma_separated_signers> -- <fn> [args...]
invoke_multisig() {
  local source="$1" contract="$2" signers_csv="$3"
  shift 3
  if [ "${1:-}" = "--" ]; then
    shift
  fi
  local xdr
  xdr="$(stellar contract invoke \
    --id "$contract" \
    --source-account "$source" \
    --network "$NETWORK" \
    --build-only \
    -- "$@")"
  local IFS=','
  local key
  for key in $signers_csv; do
    xdr="$(printf '%s' "$xdr" | stellar tx sign --sign-with-key "$key" --network "$NETWORK")"
  done
  printf '%s' "$xdr" | stellar tx send --network "$NETWORK"
}

log "1. generating and funding multisig account and 3 signers"
MULTISIG_ADDR="$(identity "$MULTISIG")"
S1_ADDR="$(identity "$SIGNER_1")"
S2_ADDR="$(identity "$SIGNER_2")"
S3_ADDR="$(identity "$SIGNER_3")"
echo "multisig: $MULTISIG_ADDR (${EXPLORER}/account/${MULTISIG_ADDR})"
echo "signer 1: $S1_ADDR"
echo "signer 2: $S2_ADDR"
echo "signer 3: $S3_ADDR"

log "2. configuring 2-of-3 signers and thresholds on $MULTISIG_ADDR"
stellar tx new set-options \
  --source-account "$MULTISIG" \
  --network "$NETWORK" \
  --signer "$S1_ADDR" --signer-weight 1

stellar tx new set-options \
  --source-account "$MULTISIG" \
  --network "$NETWORK" \
  --signer "$S2_ADDR" --signer-weight 1

stellar tx new set-options \
  --source-account "$MULTISIG" \
  --network "$NETWORK" \
  --signer "$S3_ADDR" --signer-weight 1 \
  --master-weight 0 \
  --low-threshold 2 \
  --med-threshold 2 \
  --high-threshold 2

log "verifying multisig thresholds and signers via Horizon"
curl -fsS "https://horizon-testnet.stellar.org/accounts/${MULTISIG_ADDR}" \
  | python3 -c '
import json, sys
d = json.load(sys.stdin)
t = d["thresholds"]
assert (t["low_threshold"], t["med_threshold"], t["high_threshold"]) == (2, 2, 2), f"unexpected thresholds: {t}"
weights = {s["key"]: s["weight"] for s in d["signers"]}
print("thresholds:", t)
print("signers:", weights)
'

log "3. transferring admin of record ($RECORD_ID) to multisig"
invoke_multisig "$ADMIN" "$RECORD_ID" "${ADMIN},${SIGNER_1},${SIGNER_2}" \
  -- transfer_admin --new_admin "$MULTISIG_ADDR"

log "3b. transferring admin of factory ($FACTORY_ID) to multisig"
invoke_multisig "$ADMIN" "$FACTORY_ID" "${ADMIN},${SIGNER_1},${SIGNER_2}" \
  -- transfer_admin --new_admin "$MULTISIG_ADDR"

RECORD_ADMIN="$(stellar contract invoke --id "$RECORD_ID" --source-account "$SIGNER_1" --network "$NETWORK" -- admin | tr -d '"')"
FACTORY_ADMIN="$(stellar contract invoke --id "$FACTORY_ID" --source-account "$SIGNER_1" --network "$NETWORK" -- admin | tr -d '"')"
echo "record.admin():  $RECORD_ADMIN"
echo "factory.admin(): $FACTORY_ADMIN"
if [ "$RECORD_ADMIN" != "$MULTISIG_ADDR" ] || [ "$FACTORY_ADMIN" != "$MULTISIG_ADDR" ]; then
  echo "error: admin transfer verification failed" >&2
  exit 1
fi

log "4. verifying that a SINGLE signer cannot propose an upgrade on record"
PROPOSE_XDR="$(stellar contract invoke \
  --id "$RECORD_ID" \
  --source-account "$MULTISIG_ADDR" \
  --network "$NETWORK" \
  --build-only \
  -- propose_upgrade --wasm_hash "$CIRCLE_WASM")"

SINGLE_SIGNED="$(printf '%s' "$PROPOSE_XDR" | stellar tx sign --sign-with-key "$SIGNER_1" --network "$NETWORK")"
if printf '%s' "$SINGLE_SIGNED" | stellar tx send --network "$NETWORK" >/dev/null 2>&1; then
  echo "error: single signer unexpectedly succeeded in proposing an upgrade!" >&2
  exit 1
else
  echo "PASS: single signer rejected (insufficient signature weight)"
fi

log "5. verifying that 2-of-3 signers CAN propose an upgrade on record"
DOUBLE_SIGNED="$(printf '%s' "$SINGLE_SIGNED" | stellar tx sign --sign-with-key "$SIGNER_2" --network "$NETWORK")"
printf '%s' "$DOUBLE_SIGNED" | stellar tx send --network "$NETWORK"

PENDING="$(stellar contract invoke --id "$RECORD_ID" --source-account "$SIGNER_1" --network "$NETWORK" -- pending_upgrade)"
echo "record.pending_upgrade(): $PENDING"

log "6. cancelling the test upgrade proposal with 2-of-3 signers (signer 2 + signer 3)"
invoke_multisig "$MULTISIG_ADDR" "$RECORD_ID" "${SIGNER_2},${SIGNER_3}" \
  -- cancel_upgrade

log "done: record and factory are administered by 2-of-3 multisig $MULTISIG_ADDR"
