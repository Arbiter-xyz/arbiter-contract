#!/usr/bin/env bash
#
# Admin rotation script: makes the two-step admin rotation procedure repeatable.
#
# Admin rotation in OracleEscrow is a delayed two-step flow:
# 1. Publish a rotation proposal with propose_admin_rotation (old admin signs)
# 2. Wait for the delay (ADMIN_ROTATION_DELAY_LEDGERS ledgers)
# 3. Execute the rotation with execute_admin_rotation (both old and new admin sign)
# 
# Or cancel the proposal before the delay completes with cancel_admin_rotation
# (old admin signs).
#
# This script wraps those three contract calls, providing validation and
# readability around the multi-signer authorization required.
#
# Usage:
#   ./scripts/rotate-admin.sh propose <contract> <new-admin> [--source <key>] [--network <network>]
#   ./scripts/rotate-admin.sh status <contract> [--network <network>]
#   ./scripts/rotate-admin.sh cancel <contract> [--source <key>] [--network <network>]
#   ./scripts/rotate-admin.sh execute <contract> --source <old-admin> --new-source <new-admin> [--network <network>]
#
# Examples:
#   ./scripts/rotate-admin.sh propose CABC... GDEF... --source old-key --network testnet
#   ./scripts/rotate-admin.sh status CABC... --network testnet
#   ./scripts/rotate-admin.sh cancel CABC... --source old-key --network testnet
#   ./scripts/rotate-admin.sh execute CABC... --source old-key --new-source new-key --network testnet
#
# Options:
#   --source <key>        Stellar key/identity for old admin (propose, cancel, execute)
#   --new-source <key>    Stellar key/identity for new admin (execute only)
#   --network <network>   Stellar network (default: testnet)
#   --dry-run             Show the command without executing it
#
set -euo pipefail

# --- helpers ---------------------------------------------------------------

usage() {
  sed -n '2,30p' "${BASH_SOURCE[0]}"
}

is_contract_address() {
  [[ "$1" =~ ^C[A-Z2-7]{55}$ ]]
}

is_account_address() {
  [[ "$1" =~ ^G[A-Z2-7]{55}$ ]]
}

is_valid_address() {
  is_contract_address "$1" || is_account_address "$1"
}

die() {
  echo "$@" >&2
  exit 1
}

# --- argument parsing ------------------------------------------------------

COMMAND=""
CONTRACT=""
NEW_ADMIN=""
SOURCE=""
NEW_SOURCE=""
NETWORK="testnet"
DRY_RUN=0

if [[ $# -eq 0 ]]; then
  usage
  exit 0
fi

COMMAND="$1"
shift

case "$COMMAND" in
  propose|status|cancel|execute) ;;
  -h|--help) usage; exit 0 ;;
  *) die "unknown command: $COMMAND (expected: propose, status, cancel, or execute)" ;;
esac

if [[ $# -eq 0 ]]; then
  die "$COMMAND requires a contract address"
fi

CONTRACT="$1"
shift

if ! is_contract_address "$CONTRACT"; then
  die "invalid contract address: $CONTRACT (expected C...)"
fi

# Parse command-specific arguments
case "$COMMAND" in
  propose)
    if [[ $# -eq 0 ]]; then
      die "propose requires a new admin address"
    fi
    NEW_ADMIN="$1"
    shift
    if ! is_valid_address "$NEW_ADMIN"; then
      die "invalid new admin address: $NEW_ADMIN (expected G... or C...)"
    fi
    ;;
esac

# Parse remaining flags
while [[ $# -gt 0 ]]; do
  case "$1" in
    --source) SOURCE="$2"; shift 2 ;;
    --new-source) NEW_SOURCE="$2"; shift 2 ;;
    --network) NETWORK="$2"; shift 2 ;;
    --dry-run) DRY_RUN=1; shift ;;
    *) die "unknown flag: $1" ;;
  esac
done

# --- validation ----

case "$COMMAND" in
  propose)
    # Check if new admin == current admin (fetch and compare)
    echo "Checking current admin..." >&2
    CURRENT_ADMIN=$(stellar contract invoke \
      --contract "$CONTRACT" \
      --network "$NETWORK" \
      -- get_admin 2>/dev/null | jq -r . || die "Failed to fetch current admin; check network/contract")
    
    if [[ "$CURRENT_ADMIN" == "$NEW_ADMIN" ]]; then
      die "new admin $NEW_ADMIN is the same as current admin; rotation would have no effect"
    fi
    ;;
  execute)
    if [[ -z "$SOURCE" ]]; then
      die "execute requires --source (old admin key/identity)"
    fi
    if [[ -z "$NEW_SOURCE" ]]; then
      die "execute requires --new-source (new admin key/identity)"
    fi
    ;;
esac

# --- execution -----

case "$COMMAND" in
  propose)
    echo "Proposing admin rotation to $NEW_ADMIN..." >&2
    
    # Build command with optional source
    if [[ -n "$SOURCE" ]]; then
      result=$(stellar contract invoke \
        --contract "$CONTRACT" \
        --network "$NETWORK" \
        --source "$SOURCE" \
        -- propose_admin_rotation "$NEW_ADMIN" 2>&1)
    else
      result=$(stellar contract invoke \
        --contract "$CONTRACT" \
        --network "$NETWORK" \
        -- propose_admin_rotation "$NEW_ADMIN" 2>&1)
    fi
    
    if [[ $? -ne 0 ]]; then
      die "proposal failed: $result"
    fi
    
    echo "✓ Admin rotation proposed to $NEW_ADMIN" >&2
    
    # Fetch and show the executable_at ledger
    pending=$(stellar contract invoke \
      --contract "$CONTRACT" \
      --network "$NETWORK" \
      -- get_pending_admin_rotation 2>/dev/null | jq . || echo "{}")
    
    if [[ -n "$pending" ]] && [[ "$pending" != "{}" ]]; then
      executable_at=$(echo "$pending" | jq -r '.executable_at // empty' 2>/dev/null || echo "")
      if [[ -n "$executable_at" ]]; then
        echo "✓ Executable at ledger sequence: $executable_at" >&2
      fi
    fi
    ;;
    
  status)
    pending=$(stellar contract invoke \
      --contract "$CONTRACT" \
      --network "$NETWORK" \
      -- get_pending_admin_rotation 2>&1)
    
    if [[ $? -ne 0 ]]; then
      echo "No pending admin rotation" >&2
      echo "null"
    else
      echo "$pending"
    fi
    ;;
    
  cancel)
    echo "Cancelling admin rotation..." >&2
    
    # Build command with optional source
    if [[ -n "$SOURCE" ]]; then
      result=$(stellar contract invoke \
        --contract "$CONTRACT" \
        --network "$NETWORK" \
        --source "$SOURCE" \
        -- cancel_admin_rotation 2>&1)
    else
      result=$(stellar contract invoke \
        --contract "$CONTRACT" \
        --network "$NETWORK" \
        -- cancel_admin_rotation 2>&1)
    fi
    
    if [[ $? -ne 0 ]]; then
      die "cancellation failed: $result"
    fi
    
    echo "✓ Admin rotation cancelled" >&2
    ;;
    
  execute)
    echo "Executing admin rotation (requires both old and new admin signatures)..." >&2
    
    if [[ $DRY_RUN -eq 1 ]]; then
      echo "DRY RUN: stellar contract invoke \\" >&2
      echo "  --contract $CONTRACT \\" >&2
      echo "  --network $NETWORK \\" >&2
      echo "  --source $SOURCE \\" >&2
      echo "  --new-source $NEW_SOURCE \\" >&2
      echo "  -- execute_admin_rotation" >&2
    else
      # Both signers required by execute_admin_rotation in the contract.
      # The old admin signs via --source, the new admin via --new-source.
      result=$(stellar contract invoke \
        --contract "$CONTRACT" \
        --network "$NETWORK" \
        --source "$SOURCE" \
        --new-source "$NEW_SOURCE" \
        -- execute_admin_rotation 2>&1)
      
      if [[ $? -ne 0 ]]; then
        die "execution failed: $result"
      fi
      
      echo "✓ Admin rotation executed successfully" >&2
      
      # Verify the new admin was set
      new_current=$(stellar contract invoke \
        --contract "$CONTRACT" \
        --network "$NETWORK" \
        -- get_admin 2>/dev/null | jq -r . || echo "")
      
      if [[ -n "$new_current" ]]; then
        echo "✓ Current admin is now: $new_current" >&2
      fi
    fi
    ;;
esac
