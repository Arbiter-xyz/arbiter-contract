#!/usr/bin/env bash
# verify-deployment.sh — read-only post-deploy configuration check for the
# OracleEscrow contract.
#
# This script only invokes view functions on the deployed contract and fetches
# the deployed WASM to compare its sha256 against an expected value. It never
# submits a state-changing transaction.
#
# Usage:
#   scripts/verify-deployment.sh --network <testnet|mainnet|...> \
#       --contract <CONTRACT_ID> \
#       [--env-file <path>] \
#       [--expected-admin <ADDRESS>] \
#       [--expected-token <ADDRESS>] \
#       [--expected-platform <ADDRESS>] \
#       [--expected-timeout <LEDGERS>] \
#       [--expected-wasm-sha256 <HEX>] \
#       [--source <IDENTITY>] \
#       [--rpc-url <URL>] \
#       [--network-passphrase <PASSPHRASE>] \
#       [--help]
#
# Expected values may also be supplied via an env file (KEY=VALUE lines) or
# the environment itself using:
#   EXPECTED_ADMIN, EXPECTED_TOKEN, EXPECTED_PLATFORM, EXPECTED_TIMEOUT,
#   EXPECTED_WASM_SHA256
#
# Exit codes:
#   0  all checks passed (warnings may still have been printed)
#   1  one or more checks failed
#   2  usage / setup error

set -euo pipefail

SCRIPT_NAME="$(basename "$0")"

NETWORK=""
CONTRACT=""
ENV_FILE=""
SOURCE_IDENTITY=""
RPC_URL=""
NETWORK_PASSPHRASE=""

EXPECTED_ADMIN="${EXPECTED_ADMIN:-}"
EXPECTED_TOKEN="${EXPECTED_TOKEN:-}"
EXPECTED_PLATFORM="${EXPECTED_PLATFORM:-}"
EXPECTED_TIMEOUT="${EXPECTED_TIMEOUT:-}"
EXPECTED_WASM_SHA256="${EXPECTED_WASM_SHA256:-}"

usage() {
  cat <<EOF
Usage: $SCRIPT_NAME --network <NETWORK> --contract <CONTRACT_ID> [options]

Read-only post-deploy configuration check for the OracleEscrow contract.

Required:
  --network <NETWORK>            Stellar network name (e.g. testnet, mainnet)
  --contract <CONTRACT_ID>       Deployed contract id to inspect

Expected values (flags or env file / environment):
  --expected-admin <ADDRESS>     Expected value of get_admin
  --expected-token <ADDRESS>     Expected value of get_token
  --expected-platform <ADDRESS>  Expected value of get_platform
  --expected-timeout <LEDGERS>   Expected value of get_timeout_ledgers
  --expected-wasm-sha256 <HEX>   Expected sha256 of the deployed WASM

Options:
  --env-file <PATH>              Load KEY=VALUE pairs (EXPECTED_* supported)
  --source <IDENTITY>            Source identity for stellar CLI (default: none)
  --rpc-url <URL>                Override RPC URL passed to stellar CLI
  --network-passphrase <PASS>    Override network passphrase
  -h, --help                     Show this help

Environment variables:
  EXPECTED_ADMIN, EXPECTED_TOKEN, EXPECTED_PLATFORM, EXPECTED_TIMEOUT,
  EXPECTED_WASM_SHA256

Exit codes:
  0  all checks passed
  1  one or more checks failed
  2  usage or setup error
EOF
}

log_err() {
  printf '%s: error: %s\n' "$SCRIPT_NAME" "$*" >&2
}

log_warn() {
  printf '%s: warning: %s\n' "$SCRIPT_NAME" "$*" >&2
}

die_usage() {
  log_err "$*"
  printf '\n' >&2
  usage >&2
  exit 2
}

# ---------------------------------------------------------------------------
# Argument parsing
# ---------------------------------------------------------------------------
while [ $# -gt 0 ]; do
  case "$1" in
    --network)
      [ $# -ge 2 ] || die_usage "--network requires a value"
      NETWORK="$2"; shift 2 ;;
    --network=*)
      NETWORK="${1#*=}"; shift ;;
    --contract)
      [ $# -ge 2 ] || die_usage "--contract requires a value"
      CONTRACT="$2"; shift 2 ;;
    --contract=*)
      CONTRACT="${1#*=}"; shift ;;
    --env-file)
      [ $# -ge 2 ] || die_usage "--env-file requires a value"
      ENV_FILE="$2"; shift 2 ;;
    --env-file=*)
      ENV_FILE="${1#*=}"; shift ;;
    --expected-admin)
      [ $# -ge 2 ] || die_usage "--expected-admin requires a value"
      EXPECTED_ADMIN="$2"; shift 2 ;;
    --expected-admin=*)
      EXPECTED_ADMIN="${1#*=}"; shift ;;
    --expected-token)
      [ $# -ge 2 ] || die_usage "--expected-token requires a value"
      EXPECTED_TOKEN="$2"; shift 2 ;;
    --expected-token=*)
      EXPECTED_TOKEN="${1#*=}"; shift ;;
    --expected-platform)
      [ $# -ge 2 ] || die_usage "--expected-platform requires a value"
      EXPECTED_PLATFORM="$2"; shift 2 ;;
    --expected-platform=*)
      EXPECTED_PLATFORM="${1#*=}"; shift ;;
    --expected-timeout)
      [ $# -ge 2 ] || die_usage "--expected-timeout requires a value"
      EXPECTED_TIMEOUT="$2"; shift 2 ;;
    --expected-timeout=*)
      EXPECTED_TIMEOUT="${1#*=}"; shift ;;
    --expected-wasm-sha256)
      [ $# -ge 2 ] || die_usage "--expected-wasm-sha256 requires a value"
      EXPECTED_WASM_SHA256="$2"; shift 2 ;;
    --expected-wasm-sha256=*)
      EXPECTED_WASM_SHA256="${1#*=}"; shift ;;
    --source)
      [ $# -ge 2 ] || die_usage "--source requires a value"
      SOURCE_IDENTITY="$2"; shift 2 ;;
    --source=*)
      SOURCE_IDENTITY="${1#*=}"; shift ;;
    --rpc-url)
      [ $# -ge 2 ] || die_usage "--rpc-url requires a value"
      RPC_URL="$2"; shift 2 ;;
    --rpc-url=*)
      RPC_URL="${1#*=}"; shift ;;
    --network-passphrase)
      [ $# -ge 2 ] || die_usage "--network-passphrase requires a value"
      NETWORK_PASSPHRASE="$2"; shift 2 ;;
    --network-passphrase=*)
      NETWORK_PASSPHRASE="${1#*=}"; shift ;;
    -h|--help)
      usage; exit 0 ;;
    *)
      die_usage "unknown argument: $1" ;;
  esac
done

# ---------------------------------------------------------------------------
# Env file loading (only EXPECTED_* keys are honored; values are not executed)
# ---------------------------------------------------------------------------
if [ -n "$ENV_FILE" ]; then
  if [ ! -f "$ENV_FILE" ]; then
    die_usage "env file not found: $ENV_FILE"
  fi
  while IFS= read -r line || [ -n "$line" ]; do
    # Strip CR (for CRLF files)
    line="${line%$'\r'}"
    # Skip blank lines and comments
    case "$line" in
      ''|'#'*) continue ;;
    esac
    # Only accept KEY=VALUE lines
    case "$line" in
      *=*) ;;
      *) continue ;;
    esac
    key="${line%%=*}"
    val="${line#*=}"
    # Trim surrounding whitespace from key
    key="$(printf '%s' "$key" | tr -d '[:space:]')"
    # Trim surrounding quotes from value
    case "$val" in
      \"*\") val="${val#\"}"; val="${val%\"}" ;;
      \'*\') val="${val#\'}"; val="${val%\'}" ;;
    esac
    case "$key" in
      EXPECTED_ADMIN) [ -n "$EXPECTED_ADMIN" ] || EXPECTED_ADMIN="$val" ;;
      EXPECTED_TOKEN) [ -n "$EXPECTED_TOKEN" ] || EXPECTED_TOKEN="$val" ;;
      EXPECTED_PLATFORM) [ -n "$EXPECTED_PLATFORM" ] || EXPECTED_PLATFORM="$val" ;;
      EXPECTED_TIMEOUT) [ -n "$EXPECTED_TIMEOUT" ] || EXPECTED_TIMEOUT="$val" ;;
      EXPECTED_WASM_SHA256) [ -n "$EXPECTED_WASM_SHA256" ] || EXPECTED_WASM_SHA256="$val" ;;
      *) ;;
    esac
  done < "$ENV_FILE"
fi

# ---------------------------------------------------------------------------
# Validate required inputs
# ---------------------------------------------------------------------------
[ -n "$NETWORK" ] || die_usage "--network is required"
[ -n "$CONTRACT" ] || die_usage "--contract is required"

if ! command -v stellar >/dev/null 2>&1; then
  log_err "'stellar' CLI not found in PATH"
  exit 2
fi

if ! command -v sha256sum >/dev/null 2>&1 && ! command -v shasum >/dev/null 2>&1; then
  log_err "neither 'sha256sum' nor 'shasum' found in PATH"
  exit 2
fi

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------
# Build common stellar CLI args for read-only invocations.
STELLAR_COMMON_ARGS=(--network "$NETWORK")
if [ -n "$SOURCE_IDENTITY" ]; then
  STELLAR_COMMON_ARGS+=(--source "$SOURCE_IDENTITY")
fi
if [ -n "$RPC_URL" ]; then
  STELLAR_COMMON_ARGS+=(--rpc-url "$RPC_URL")
fi
if [ -n "$NETWORK_PASSPHRASE" ]; then
  STELLAR_COMMON_ARGS+=(--network-passphrase "$NETWORK_PASSPHRASE")
fi

# invoke_view <function_name>
# Runs a read-only contract view function and prints its raw output.
invoke_view() {
  local fn="$1"
  stellar contract invoke \
    "${STELLAR_COMMON_ARGS[@]}" \
    --id "$CONTRACT" \
    -- "$fn" 2>/dev/null
}

# normalize_value <raw>
# Strips surrounding whitespace and quotes from a CLI output value.
normalize_value() {
  local v="$1"
  # Trim leading/trailing whitespace
  v="$(printf '%s' "$v" | sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//')"
  # Strip a single pair of surrounding double quotes if present
  case "$v" in
    \"*\") v="${v#\"}"; v="${v%\"}" ;;
  esac
  printf '%s' "$v"
}

# compute_sha256 <file>
compute_sha256() {
  local f="$1"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$f" | awk '{print $1}'
  else
    shasum -a 256 "$f" | awk '{print $1}'
  fi
}

# ---------------------------------------------------------------------------
# Result tracking
# ---------------------------------------------------------------------------
FAILURES=0
WARNINGS=0

# Parallel arrays (bash 3.2 compatible) for the PASS/FAIL table.
CHECK_NAMES=()
CHECK_EXPECTED=()
CHECK_ACTUAL=()
CHECK_STATUS=()

record_result() {
  local name="$1" expected="$2" actual="$3" status="$4"
  CHECK_NAMES+=("$name")
  CHECK_EXPECTED+=("$expected")
  CHECK_ACTUAL+=("$actual")
  CHECK_STATUS+=("$status")
  if [ "$status" = "FAIL" ]; then
    FAILURES=$((FAILURES + 1))
  fi
}

# check_expected <name> <expected> <actual>
# Records PASS/FAIL/SKIP based on whether an expected value was provided.
check_expected() {
  local name="$1" expected="$2" actual="$3"
  if [ -z "$expected" ]; then
    record_result "$name" "(not set)" "$actual" "SKIP"
    return
  fi
  if [ "$expected" = "$actual" ]; then
    record_result "$name" "$expected" "$actual" "PASS"
  else
    record_result "$name" "$expected" "$actual" "FAIL"
  fi
}

# ---------------------------------------------------------------------------
# Read-only view calls
# ---------------------------------------------------------------------------
printf 'Verifying deployment of %s on %s\n' "$CONTRACT" "$NETWORK"
printf 'Using read-only view calls only; no state-changing transactions.\n\n'

# get_admin
ACTUAL_ADMIN=""
if RAW="$(invoke_view get_admin)"; then
  ACTUAL_ADMIN="$(normalize_value "$RAW")"
else
  ACTUAL_ADMIN="<error>"
fi
check_expected "get_admin" "$EXPECTED_ADMIN" "$ACTUAL_ADMIN"

# get_token
ACTUAL_TOKEN=""
if RAW="$(invoke_view get_token)"; then
  ACTUAL_TOKEN="$(normalize_value "$RAW")"
else
  ACTUAL_TOKEN="<error>"
fi
check_expected "get_token" "$EXPECTED_TOKEN" "$ACTUAL_TOKEN"

# get_platform
ACTUAL_PLATFORM=""
if RAW="$(invoke_view get_platform)"; then
  ACTUAL_PLATFORM="$(normalize_value "$RAW")"
else
  ACTUAL_PLATFORM="<error>"
fi
check_expected "get_platform" "$EXPECTED_PLATFORM" "$ACTUAL_PLATFORM"

# get_timeout_ledgers
ACTUAL_TIMEOUT=""
if RAW="$(invoke_view get_timeout_ledgers)"; then
  ACTUAL_TIMEOUT="$(normalize_value "$RAW")"
else
  ACTUAL_TIMEOUT="<error>"
fi
check_expected "get_timeout_ledgers" "$EXPECTED_TIMEOUT" "$ACTUAL_TIMEOUT"

# version (informational; no expected value)
ACTUAL_VERSION=""
if RAW="$(invoke_view version)"; then
  ACTUAL_VERSION="$(normalize_value "$RAW")"
else
  ACTUAL_VERSION="<error>"
fi
record_result "version" "(info)" "$ACTUAL_VERSION" "INFO"

# is_paused (informational; no expected value)
ACTUAL_PAUSED=""
if RAW="$(invoke_view is_paused)"; then
  ACTUAL_PAUSED="$(normalize_value "$RAW")"
else
  ACTUAL_PAUSED="<error>"
fi
record_result "is_paused" "(info)" "$ACTUAL_PAUSED" "INFO"

# get_resolver (informational; no expected value)
ACTUAL_RESOLVER=""
if RAW="$(invoke_view get_resolver)"; then
  ACTUAL_RESOLVER="$(normalize_value "$RAW")"
else
  ACTUAL_RESOLVER="<error>"
fi
record_result "get_resolver" "(info)" "$ACTUAL_RESOLVER" "INFO"

# get_pending_upgrade (warn if present)
ACTUAL_PENDING_UPGRADE=""
if RAW="$(invoke_view get_pending_upgrade)"; then
  ACTUAL_PENDING_UPGRADE="$(normalize_value "$RAW")"
else
  ACTUAL_PENDING_UPGRADE="<error>"
fi
record_result "get_pending_upgrade" "(info)" "$ACTUAL_PENDING_UPGRADE" "INFO"
case "$ACTUAL_PENDING_UPGRADE" in
  ""|"None"|"none"|"null"|"<error>") ;;
  *)
    log_warn "pending upgrade detected: $ACTUAL_PENDING_UPGRADE"
    WARNINGS=$((WARNINGS + 1))
    ;;
esac

# get_pending_admin_rotation (warn if present)
ACTUAL_PENDING_ROTATION=""
if RAW="$(invoke_view get_pending_admin_rotation)"; then
  ACTUAL_PENDING_ROTATION="$(normalize_value "$RAW")"
else
  ACTUAL_PENDING_ROTATION="<error>"
fi
record_result "get_pending_admin_rotation" "(info)" "$ACTUAL_PENDING_ROTATION" "INFO"
case "$ACTUAL_PENDING_ROTATION" in
  ""|"None"|"none"|"null"|"<error>") ;;
  *)
    log_warn "pending admin rotation detected: $ACTUAL_PENDING_ROTATION"
    WARNINGS=$((WARNINGS + 1))
    ;;
esac

# ---------------------------------------------------------------------------
# WASM hash check
# ---------------------------------------------------------------------------
ACTUAL_WASM_SHA256=""
WASM_TMP=""
if WASM_TMP="$(mktemp 2>/dev/null)"; then
  if stellar contract fetch \
      "${STELLAR_COMMON_ARGS[@]}" \
      --id "$CONTRACT" \
      --out-file "$WASM_TMP" >/dev/null 2>&1; then
    ACTUAL_WASM_SHA256="$(compute_sha256 "$WASM_TMP")"
  else
    ACTUAL_WASM_SHA256="<error>"
  fi
  rm -f "$WASM_TMP"
else
  ACTUAL_WASM_SHA256="<error>"
fi
check_expected "wasm_sha256" "$EXPECTED_WASM_SHA256" "$ACTUAL_WASM_SHA256"

# ---------------------------------------------------------------------------
# Print PASS/FAIL table
# ---------------------------------------------------------------------------
printf '\n%-28s %-12s %s\n' "CHECK" "STATUS" "DETAIL"
printf '%-28s %-12s %s\n' "----------------------------" "------------" "----------------------------------------"

i=0
count=${#CHECK_NAMES[@]}
while [ "$i" -lt "$count" ]; do
  name="${CHECK_NAMES[$i]}"
  status="${CHECK_STATUS[$i]}"
  expected="${CHECK_EXPECTED[$i]}"
  actual="${CHECK_ACTUAL[$i]}"
  case "$status" in
    PASS)
      detail="expected=$expected actual=$actual"
      ;;
    FAIL)
      detail="expected=$expected actual=$actual"
      ;;
    SKIP)
      detail="actual=$actual (no expected value provided)"
      ;;
    INFO)
      detail="actual=$actual"
      ;;
    *)
      detail="expected=$expected actual=$actual"
      ;;
  esac
  printf '%-28s %-12s %s\n' "$name" "$status" "$detail"
  i=$((i + 1))
done

printf '\n'
if [ "$FAILURES" -gt 0 ]; then
  printf 'RESULT: FAIL (%d check(s) failed, %d warning(s))\n' "$FAILURES" "$WARNINGS"
  exit 1
fi

if [ "$WARNINGS" -gt 0 ]; then
  printf 'RESULT: PASS with %d warning(s)\n' "$WARNINGS"
else
  printf 'RESULT: PASS\n'
fi
exit 0