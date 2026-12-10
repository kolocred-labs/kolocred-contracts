#!/usr/bin/env bash
# Proposes or executes a time-locked circle wasm update on testnet.
#
# Usage:
#   scripts/set-circle-wasm-testnet.sh propose [wasm_hash]
#   scripts/set-circle-wasm-testnet.sh execute
#   scripts/set-circle-wasm-testnet.sh cancel
#
# Environment (all optional):
#   STELLAR_NETWORK   network name from CLI config (default: testnet)
#   ADMIN             admin identity               (default: kolocred-admin)
set -euo pipefail

cd "$(dirname "$0")/.."

NETWORK="${STELLAR_NETWORK:-testnet}"
ADMIN="${ADMIN:-kolocred-admin}"
ACTION="${1:-}"
DEPLOY_FILE="deployments/${NETWORK}.json"

if [ "$NETWORK" = "mainnet" ] || [ "$NETWORK" = "pubnet" ]; then
  echo "error: this script is for test networks only" >&2
  exit 1
fi

FACTORY_ID="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["factory"])' "$DEPLOY_FILE")"

case "$ACTION" in
  propose)
    WASM_HASH="${2:-}"
    if [ -z "$WASM_HASH" ]; then
      stellar contract build --locked
      WASM_HASH="$(stellar contract upload --wasm target/wasm32v1-none/release/kolocred_circle.wasm \
        --source-account "$ADMIN" --network "$NETWORK")"
    fi
    echo "Proposing circle wasm $WASM_HASH on factory $FACTORY_ID..." >&2
    stellar contract invoke --id "$FACTORY_ID" --source-account "$ADMIN" --network "$NETWORK" -- \
      propose_circle_wasm --circle_wasm "$WASM_HASH"
    echo "Wait UPGRADE_DELAY_LEDGERS (34,560 ledgers, ~2 days), then run: $0 execute" >&2
    ;;
  execute)
    echo "Executing pending circle wasm on factory $FACTORY_ID..." >&2
    stellar contract invoke --id "$FACTORY_ID" --source-account "$ADMIN" --network "$NETWORK" -- \
      execute_circle_wasm
    ;;
  cancel)
    echo "Cancelling pending circle wasm on factory $FACTORY_ID..." >&2
    stellar contract invoke --id "$FACTORY_ID" --source-account "$ADMIN" --network "$NETWORK" -- \
      cancel_circle_wasm
    ;;
  *)
    echo "Usage: $0 {propose [wasm_hash]|execute|cancel}" >&2
    exit 1
    ;;
esac
