#!/usr/bin/env bash
# deploy-fee-vesting.sh
#
# Deploy and verify the fee-vesting contract.
#
# The fee-vesting contract is deployed independently of oracle_escrow and its
# __constructor takes (admin, beneficiary, token, start, cliff, end, total).
# This script validates every constructor argument before building and
# deploying, then reads back beneficiary() and vested_amount() to confirm the
# deployment.
#
# Usage:
#   scripts/deploy-fee-vesting.sh \
#     --admin G... \
#     --beneficiary G... \
#     --token C... \
#     --start 1700000000 \
#     --cliff 1702592000 \
#     --end 1731536000 \
#     --total 1000000000 \
#     [--network testnet] [--source default] [--dry-run]
#
# Bash 3.2 compatible.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
CONTRACT_DIR="${REPO_ROOT}/contracts/fee-vesting"
WASM_PATH="${CONTRACT_DIR}/target/wasm32-unknown-unknown/release/fee_vesting.wasm"

# ---------------------------------------------------------------------------
# Defaults
# ---------------------------------------------------------------------------
ADMIN=""
BENEFICIARY=""
TOKEN=""
START=""
CLIFF=""
END=""
TOTAL=""
NETWORK="testnet"
SOURCE="default"
DRY_RUN=0

# Plausible unix-seconds range for vesting timestamps: 2020-01-01 .. 2100-01-01.
MIN_TIMESTAMP=1577836800
MAX_TIMESTAMP=4102444800

usage() {
  cat <<'EOF'
Deploy and verify the fee-vesting contract.

Required flags (in constructor order):
  --admin <G...>         Admin address (Stellar account)
  --beneficiary <G...>   Beneficiary address (Stellar account)
  --token <C...>         Token contract address (Stellar contract)
  --start <unix>         Vesting start timestamp (unix seconds)
  --cliff <unix>         Vesting cliff timestamp (unix seconds)
  --end <unix>           Vesting end timestamp (unix seconds)
  --total <int>          Total amount to vest (must be > 0)

Optional flags:
  --network <name>       Stellar network (default: testnet)
  --source <identity>    Stellar CLI source identity (default: default)
  --dry-run              Print the planned invocation without submitting
  -h, --help             Show this help

Validation:
  - Addresses must look like G... (account) or C... (contract).
  - start <= cliff <= end.
  - total > 0.
  - Timestamps must be unix seconds in a plausible range (2020..2100).
EOF
}

die() {
  echo "error: $*" >&2
  exit 1
}

log() {
  echo "[deploy-fee-vesting] $*"
}

# ---------------------------------------------------------------------------
# Argument parsing
# ---------------------------------------------------------------------------
while [ $# -gt 0 ]; do
  case "$1" in
    --admin)
      [ $# -ge 2 ] || die "--admin requires a value"
      ADMIN="$2"; shift 2 ;;
    --beneficiary)
      [ $# -ge 2 ] || die "--beneficiary requires a value"
      BENEFICIARY="$2"; shift 2 ;;
    --token)
      [ $# -ge 2 ] || die "--token requires a value"
      TOKEN="$2"; shift 2 ;;
    --start)
      [ $# -ge 2 ] || die "--start requires a value"
      START="$2"; shift 2 ;;
    --cliff)
      [ $# -ge 2 ] || die "--cliff requires a value"
      CLIFF="$2"; shift 2 ;;
    --end)
      [ $# -ge 2 ] || die "--end requires a value"
      END="$2"; shift 2 ;;
    --total)
      [ $# -ge 2 ] || die "--total requires a value"
      TOTAL="$2"; shift 2 ;;
    --network)
      [ $# -ge 2 ] || die "--network requires a value"
      NETWORK="$2"; shift 2 ;;
    --source)
      [ $# -ge 2 ] || die "--source requires a value"
      SOURCE="$2"; shift 2 ;;
    --dry-run)
      DRY_RUN=1; shift ;;
    -h|--help)
      usage; exit 0 ;;
    *)
      die "unknown argument: $1 (use --help)" ;;
  esac
done

# ---------------------------------------------------------------------------
# Validation helpers
# ---------------------------------------------------------------------------
is_uint() {
  case "$1" in
    ''|*[!0-9]*) return 1 ;;
    *) return 0 ;;
  esac
}

# Stellar strkey addresses are base32 (A-Z, 2-7). G... = account, C... = contract.
# Full length is 56 characters; we check shape and length.
is_account_address() {
  case "$1" in
    G*) ;;
    *) return 1 ;;
  esac
  [ "${#1}" -eq 56 ] || return 1
  case "$1" in
    *[!A-Z2-7]*) return 1 ;;
  esac
  return 0
}

is_contract_address() {
  case "$1" in
    C*) ;;
    *) return 1 ;;
  esac
  [ "${#1}" -eq 56 ] || return 1
  case "$1" in
    *[!A-Z2-7]*) return 1 ;;
  esac
  return 0
}

validate_timestamp() {
  local name="$1" value="$2"
  is_uint "$value" || die "${name} must be an integer unix timestamp, got: ${value}"
  if [ "$value" -lt "$MIN_TIMESTAMP" ] || [ "$value" -gt "$MAX_TIMESTAMP" ]; then
    die "${name} (${value}) is outside the plausible unix-seconds range [${MIN_TIMESTAMP}, ${MAX_TIMESTAMP}]"
  fi
}

# ---------------------------------------------------------------------------
# Validate required flags
# ---------------------------------------------------------------------------
[ -n "$ADMIN" ] || die "--admin is required"
[ -n "$BENEFICIARY" ] || die "--beneficiary is required"
[ -n "$TOKEN" ] || die "--token is required"
[ -n "$START" ] || die "--start is required"
[ -n "$CLIFF" ] || die "--cliff is required"
[ -n "$END" ] || die "--end is required"
[ -n "$TOTAL" ] || die "--total is required"

is_account_address "$ADMIN" || die "--admin must be a valid G... account address (56 base32 chars), got: ${ADMIN}"
is_account_address "$BENEFICIARY" || die "--beneficiary must be a valid G... account address (56 base32 chars), got: ${BENEFICIARY}"
is_contract_address "$TOKEN" || die "--token must be a valid C... contract address (56 base32 chars), got: ${TOKEN}"

validate_timestamp "--start" "$START"
validate_timestamp "--cliff" "$CLIFF"
validate_timestamp "--end" "$END"

is_uint "$TOTAL" || die "--total must be a positive integer, got: ${TOTAL}"
[ "$TOTAL" -gt 0 ] || die "--total must be > 0, got: ${TOTAL}"

[ "$START" -le "$CLIFF" ] || die "--start (${START}) must be <= --cliff (${CLIFF})"
[ "$CLIFF" -le "$END" ] || die "--cliff (${CLIFF}) must be <= --end (${END})"

# ---------------------------------------------------------------------------
# Build
# ---------------------------------------------------------------------------
log "Building fee_vesting.wasm..."
if [ "$DRY_RUN" -eq 1 ]; then
  log "[dry-run] would run: (cd ${CONTRACT_DIR} && stellar contract build)"
else
  (cd "$CONTRACT_DIR" && stellar contract build)
  [ -f "$WASM_PATH" ] || die "expected wasm not found at ${WASM_PATH}"
fi

# ---------------------------------------------------------------------------
# Deploy
# ---------------------------------------------------------------------------
DEPLOY_CMD=(
  stellar contract deploy
  --wasm "$WASM_PATH"
  --network "$NETWORK"
  --source "$SOURCE"
  --admin "$ADMIN"
  --beneficiary "$BENEFICIARY"
  --token "$TOKEN"
  --start "$START"
  --cliff "$CLIFF"
  --end "$END"
  --total "$TOTAL"
)

log "Planned deploy invocation:"
printf '  %s\n' "${DEPLOY_CMD[*]}"

if [ "$DRY_RUN" -eq 1 ]; then
  log "[dry-run] skipping deploy and verification."
  exit 0
fi

log "Deploying fee-vesting contract..."
CONTRACT_ID="$("${DEPLOY_CMD[@]}")"
CONTRACT_ID="$(printf '%s' "$CONTRACT_ID" | tr -d '[:space:]')"
[ -n "$CONTRACT_ID" ] || die "deploy did not return a contract id"
is_contract_address "$CONTRACT_ID" || die "deploy returned an unexpected contract id: ${CONTRACT_ID}"
log "Deployed fee-vesting contract: ${CONTRACT_ID}"

# ---------------------------------------------------------------------------
# Verify
# ---------------------------------------------------------------------------
log "Reading back beneficiary()..."
BENEFICIARY_ONCHAIN="$(
  stellar contract invoke \
    --id "$CONTRACT_ID" \
    --network "$NETWORK" \
    --source "$SOURCE" \
    -- beneficiary
)"
BENEFICIARY_ONCHAIN="$(printf '%s' "$BENEFICIARY_ONCHAIN" | tr -d '[:space:]"')"
[ "$BENEFICIARY_ONCHAIN" = "$BENEFICIARY" ] \
  || die "beneficiary mismatch: expected ${BENEFICIARY}, got ${BENEFICIARY_ONCHAIN}"

log "Reading back vested_amount()..."
VESTED_AMOUNT="$(
  stellar contract invoke \
    --id "$CONTRACT_ID" \
    --network "$NETWORK" \
    --source "$SOURCE" \
    -- vested_amount
)"
VESTED_AMOUNT="$(printf '%s' "$VESTED_AMOUNT" | tr -d '[:space:]"')"

# ---------------------------------------------------------------------------
# Print schedule
# ---------------------------------------------------------------------------
log "Vesting schedule:"
cat <<EOF
  contract:     ${CONTRACT_ID}
  admin:        ${ADMIN}
  beneficiary:  ${BENEFICIARY}
  token:        ${TOKEN}
  start:        ${START}
  cliff:        ${CLIFF}
  end:          ${END}
  total:        ${TOTAL}
  vested now:   ${VESTED_AMOUNT}
EOF

log "Done."
</｜｜DSML｜｜ parameter>
</｜｜DSML｜｜ invoke>
</｜｜DSML｜｜ calls>