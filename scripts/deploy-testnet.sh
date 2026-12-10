#!/usr/bin/env bash
# Builds the contracts and deploys them to testnet in the order given in
# SPEC.md ("Deployment order"), then writes every id to
# deployments/testnet.json.
#
# Needs the Stellar CLI (stellar 28+) and network access. Identities are kept
# in the Stellar CLI's own key store, never in this repo; missing ones are
# generated and funded by Friendbot.
#
# Testnet only. Circles save in a test USDC issued by the admin identity and
# wrapped in its Stellar Asset Contract (see docs/DECISIONS.md).
#
# Environment (all optional):
#   STELLAR_NETWORK   network name from the CLI config      (default: testnet)
#   ADMIN             identity that deploys and administers (default: kolocred-admin)
set -euo pipefail

cd "$(dirname "$0")/.."

NETWORK="${STELLAR_NETWORK:-testnet}"
ADMIN="${ADMIN:-kolocred-admin}"
WASM_DIR="target/wasm32v1-none/release"
OUT="deployments/${NETWORK}.json"

if [ "$NETWORK" = "mainnet" ] || [ "$NETWORK" = "pubnet" ]; then
  echo "error: this script is for test networks only" >&2
  exit 1
fi

log() { printf '\n==> %s\n' "$*" >&2; }

# Prints the address of identity $1, generating and funding it if missing.
identity() {
  if ! stellar keys address "$1" >/dev/null 2>&1; then
    log "generating and funding identity $1"
    stellar keys generate "$1" --network "$NETWORK" --fund >/dev/null
  fi
  stellar keys address "$1"
}

invoke() {
  local id="$1"
  shift
  stellar contract invoke --id "$id" --source-account "$ADMIN" --network "$NETWORK" -- "$@"
}

log "building contracts"
stellar contract build --locked

ADMIN_ADDRESS="$(identity "$ADMIN")"

USDC_ASSET="USDC:${ADMIN_ADDRESS}"
log "deploying the Stellar Asset Contract for $USDC_ASSET"
if ! USDC_ID="$(stellar contract asset deploy --asset "$USDC_ASSET" \
  --source-account "$ADMIN" --network "$NETWORK" 2>/dev/null)"; then
  # Already deployed by an earlier run: the id is derived from the asset.
  USDC_ID="$(stellar contract id asset --asset "$USDC_ASSET" --network "$NETWORK")"
fi

log "deploying record"
RECORD_ID="$(stellar contract deploy --wasm "$WASM_DIR/kolocred_record.wasm" \
  --source-account "$ADMIN" --network "$NETWORK" -- --admin "$ADMIN_ADDRESS")"

log "installing the circle wasm"
CIRCLE_WASM="$(stellar contract upload --wasm "$WASM_DIR/kolocred_circle.wasm" \
  --source-account "$ADMIN" --network "$NETWORK")"

log "deploying factory"
FACTORY_ID="$(stellar contract deploy --wasm "$WASM_DIR/kolocred_factory.wasm" \
  --source-account "$ADMIN" --network "$NETWORK" -- \
  --admin "$ADMIN_ADDRESS" --circle_wasm "$CIRCLE_WASM" --record "$RECORD_ID")"

log "linking the record to the factory"
invoke "$RECORD_ID" set_factory --factory "$FACTORY_ID" >/dev/null

TESTNET_XLM="CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC"
log "allowing testnet XLM and test USDC on the factory"
invoke "$FACTORY_ID" allow_asset --asset "$TESTNET_XLM" >/dev/null
invoke "$FACTORY_ID" allow_asset --asset "$USDC_ID" >/dev/null

mkdir -p deployments
cat > "$OUT" <<EOF
{
  "network": "$NETWORK",
  "deployed_at": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "admin": "$ADMIN_ADDRESS",
  "usdc": { "asset": "$USDC_ASSET", "contract": "$USDC_ID" },
  "record": "$RECORD_ID",
  "factory": "$FACTORY_ID",
  "circle_wasm": "$CIRCLE_WASM"
}
EOF
log "wrote $OUT"
cat "$OUT"
