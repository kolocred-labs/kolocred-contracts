#!/usr/bin/env bash
# Runs one full savings circle on testnet against the contracts in
# deployments/testnet.json, with three-minute rounds, and prints each member's
# savings record at the end. About 17 minutes.
#
#   round 1: everyone pays on time
#   round 2: the last member pays late
#   round 3: the fourth member misses; their collateral covers the pot
#   round 4 and 5: everyone pays on time
#
# Then every member withdraws what is left of their collateral.
#
# Needs the Stellar CLI (stellar 28+), python3 and network access. Member
# identities (kolocred-member-1 to 5) live in the Stellar CLI key store and
# are generated and funded by Friendbot when missing. Testnet only.
#
# Environment (all optional):
#   STELLAR_NETWORK   network name from the CLI config      (default: testnet)
#   ADMIN             identity that issues the test USDC    (default: kolocred-admin)
#   ROUND_SECS        length of a round                     (default: 180)
#   GRACE_SECS        late period after each due time       (default: 60)
#
# Transactions are sent one at a time: the CLI does not handle several at once
# reliably, and a round must leave time for five payments before it is due.
set -euo pipefail

cd "$(dirname "$0")/.."

NETWORK="${STELLAR_NETWORK:-testnet}"
ADMIN="${ADMIN:-kolocred-admin}"
ROUND_SECS="${ROUND_SECS:-180}"
GRACE_SECS="${GRACE_SECS:-60}"
DEPLOYMENT="deployments/${NETWORK}.json"
CONTRIBUTION=100000000 # 10 USDC

if [ "$NETWORK" = "mainnet" ] || [ "$NETWORK" = "pubnet" ]; then
  echo "error: this script is for test networks only" >&2
  exit 1
fi
if [ ! -f "$DEPLOYMENT" ]; then
  echo "error: $DEPLOYMENT not found; run scripts/deploy-testnet.sh first" >&2
  exit 1
fi

json() { python3 -c "import json,sys; print(json.load(open(sys.argv[1]))$1)" "$DEPLOYMENT"; }
FACTORY="$(json "['factory']")"
USDC="$(json "['usdc']['contract']")"
USDC_ASSET="$(json "['usdc']['asset']")"

log() { printf '\n==> %s\n' "$*" >&2; }

identity() {
  if ! stellar keys address "$1" >/dev/null 2>&1; then
    stellar keys generate "$1" --network "$NETWORK" --fund >/dev/null
  fi
  stellar keys address "$1"
}

# invoke <source identity> <contract> <function> [args...]
invoke() {
  local source="$1" id="$2"
  shift 2
  local err
  err="$(mktemp)"
  if ! stellar contract invoke --id "$id" --source-account "$source" --network "$NETWORK" -- "$@" 2>"$err"; then
    echo "error: $* failed:" >&2
    tail -3 "$err" >&2
    rm -f "$err"
    return 1
  fi
  rm -f "$err"
}

# Waits until the wall clock is past unix time $1 (ledgers close every ~5 s).
wait_until() {
  local target="$1" now
  now="$(date +%s)"
  if [ "$now" -lt "$target" ]; then
    sleep "$((target - now))"
  fi
}

NAMES=(kolocred-member-1 kolocred-member-2 kolocred-member-3 kolocred-member-4 kolocred-member-5)
ADDRESSES=()
log "preparing 5 members with test USDC"
for name in "${NAMES[@]}"; do
  address="$(identity "$name")"
  ADDRESSES+=("$address")
  stellar tx new change-trust --source-account "$name" --line "$USDC_ASSET" \
    --network "$NETWORK" >/dev/null 2>&1 || true
  invoke "$ADMIN" "$USDC" mint --to "$address" --amount 1000000000 >/dev/null
done

members_json="$(printf '"%s",' "${ADDRESSES[@]}")"
config="{\"organizer\":\"${ADDRESSES[0]}\",\"asset\":\"$USDC\",\"contribution\":\"$CONTRIBUTION\",\"collateral_rounds\":1,\"members\":[${members_json%,}],\"round_secs\":$ROUND_SECS,\"grace_secs\":$GRACE_SECS}"

log "creating the circle"
CIRCLE="$(invoke "${NAMES[0]}" "$FACTORY" create_circle --config "$config" | tr -d '"')"
echo "circle: $CIRCLE"

log "members join and post collateral"
for name in "${NAMES[@]}"; do
  invoke "$name" "$CIRCLE" join --member "$(stellar keys address "$name")" >/dev/null
done

log "organizer starts the circle"
invoke "${NAMES[0]}" "$CIRCLE" start >/dev/null

# pay <round> <member indexes...>: those members pay, one after another.
pay() {
  local round="$1"
  shift
  for i in "$@"; do
    invoke "${NAMES[$i]}" "$CIRCLE" contribute --member "${ADDRESSES[$i]}" >/dev/null
  done
  echo "round $round: paid by members $(printf '%s ' "$@" | awk '{for(i=1;i<=NF;i++) printf "%d ", $i+1}')"
}

close() {
  local round="$1" closes
  closes="$(invoke "${NAMES[0]}" "$CIRCLE" closes_at --round "$round" | tr -d '"')"
  wait_until "$((closes + 6))"
  invoke "${NAMES[0]}" "$CIRCLE" close_round >/dev/null
  echo "round $round: closed, pot paid to member $round"
}

pay 1 0 1 2 3 4
close 1

pay 2 0 1 2 3
due="$(invoke "${NAMES[0]}" "$CIRCLE" due_at --round 2 | tr -d '"')"
wait_until "$((due + 6))"
pay 2 4
close 2

pay 3 0 1 2 4
close 3

pay 4 0 1 2 3 4
close 4

pay 5 0 1 2 3 4
close 5

log "members withdraw what is left"
for i in "${!NAMES[@]}"; do
  # The member who missed a round has no collateral left to withdraw.
  if invoke "${NAMES[$i]}" "$CIRCLE" member --member "${ADDRESSES[$i]}" | grep -q '"claimable":"0"'; then
    echo "member $((i + 1)): nothing left to withdraw"
  else
    invoke "${NAMES[$i]}" "$CIRCLE" withdraw --member "${ADDRESSES[$i]}" >/dev/null
    echo "member $((i + 1)): withdrew their collateral"
  fi
done

RECORD="$(json "['record']")"
log "savings records"
for i in "${!NAMES[@]}"; do
  echo "member $((i + 1)) ${ADDRESSES[$i]}: $(invoke "${NAMES[0]}" "$RECORD" summary --member "${ADDRESSES[$i]}")"
done
echo "circle: $CIRCLE"
