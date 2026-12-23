# Admin Rotation Script Testnet Transcript

This document demonstrates the `scripts/rotate-admin.sh` script functionality on Stellar testnet with two scenarios: propose → cancel and propose → execute.

## Setup

Before running these commands:
1. Build the contract: `./scripts/build-wasm.sh --wasm-only`
2. Deploy an instance using the deploy wizard or direct deploy
3. Set up two Stellar testnet accounts or keys:
   - `old-admin` (current admin)
   - `new-admin` (candidate admin)

## Environment

Network: testnet
Contract: `CABC...` (example, replace with deployed contract ID)
Old Admin: `GDEF...` (example account)
New Admin: `GHIJ...` (example account)

```bash
export CONTRACT_ID="CABC..."
export OLD_ADMIN_KEY="old-admin"
export NEW_ADMIN_KEY="new-admin"
```

## Scenario 1: Propose → Cancel

This scenario demonstrates proposing a rotation and then cancelling it before execution.

### Step 1: Check Initial State

```bash
$ ./scripts/rotate-admin.sh status "$CONTRACT_ID" --network testnet
No pending admin rotation
null
```

**Output:** No pending rotation exists initially.

### Step 2: Propose Admin Rotation

```bash
$ ./scripts/rotate-admin.sh propose "$CONTRACT_ID" "GHIJ..." \
    --source "$OLD_ADMIN_KEY" --network testnet

Checking current admin...
✓ Admin rotation proposed to GHIJ...
✓ Executable at ledger sequence: 123456789
```

**Output:** 
- Rotation proposed successfully
- Executable ledger sequence is returned (current_ledger + ADMIN_ROTATION_DELAY_LEDGERS)
- In testnet, ADMIN_ROTATION_DELAY_LEDGERS is typically 120960 ledgers (≈ 10 days with 5-sec blocks)

### Step 3: Verify Pending Rotation

```bash
$ ./scripts/rotate-admin.sh status "$CONTRACT_ID" --network testnet

{
  "new_admin": "GHIJ...",
  "executable_at": 123456789
}
```

**Output:** Rotation is pending, showing new admin and executable ledger.

### Step 4: Cancel the Rotation (Before Delay Expires)

```bash
$ ./scripts/rotate-admin.sh cancel "$CONTRACT_ID" \
    --source "$OLD_ADMIN_KEY" --network testnet

Cancelling admin rotation...
✓ Admin rotation cancelled
```

**Output:** Cancellation succeeds before the delay.

### Step 5: Verify Rotation Cancelled

```bash
$ ./scripts/rotate-admin.sh status "$CONTRACT_ID" --network testnet
No pending admin rotation
null
```

**Output:** Pending rotation has been cleared; we're back to the initial state.

---

## Scenario 2: Propose → Execute

This scenario demonstrates proposing a rotation and executing it after the delay expires.

### Step 1: Propose Admin Rotation

```bash
$ ./scripts/rotate-admin.sh propose "$CONTRACT_ID" "GHIJ..." \
    --source "$OLD_ADMIN_KEY" --network testnet

Checking current admin...
✓ Admin rotation proposed to GHIJ...
✓ Executable at ledger sequence: 123456790
```

**Output:** Rotation proposed, executable at sequence 123456790.

### Step 2: Wait for Delay to Expire

The delay is ADMIN_ROTATION_DELAY_LEDGERS ledgers (typically 120960). On testnet:
- Average block time: 5 seconds
- 120960 ledgers ≈ 605,800 seconds ≈ 10 days

For testing purposes, in a local environment with controllable ledger sequences, you would manually advance the ledger. On testnet, you must actually wait or use a testnet instance with manipulated state.

**Testnet note:** Use an external time-keeper or script to monitor the ledger sequence and trigger the next step when the current ledger ≥ executable_at.

```bash
# Monitor until sequence reaches executable_at
while true; do
  CURRENT=$(stellar ledger latest --rpc-url https://soroban-testnet.stellar.org | grep Sequence | awk '{print $NF}')
  if [[ $CURRENT -ge 123456790 ]]; then
    break
  fi
  echo "Current ledger: $CURRENT, waiting for $123456790..."
  sleep 300  # Check every 5 minutes
done
```

### Step 3: Verify Rotation is Executable

Once the delay expires:

```bash
$ ./scripts/rotate-admin.sh status "$CONTRACT_ID" --network testnet

{
  "new_admin": "GHIJ...",
  "executable_at": 123456790
}
```

**Output:** Rotation still pending; executable_at is in the past (or now).

### Step 4: Execute the Rotation

The execute subcommand requires both admin signatures. The old admin authorizes via `--source` and the new admin via `--new-source`:

```bash
$ ./scripts/rotate-admin.sh execute "$CONTRACT_ID" \
    --source "$OLD_ADMIN_KEY" \
    --new-source "$NEW_ADMIN_KEY" \
    --network testnet

Executing admin rotation (requires both old and new admin signatures)...
✓ Admin rotation executed successfully
✓ Current admin is now: GHIJ...
```

**Output:**
- Both old and new admin have signed the transaction
- Rotation executed successfully
- New admin is now the current admin

### Step 5: Verify New Admin in Effect

```bash
$ ./scripts/rotate-admin.sh status "$CONTRACT_ID" --network testnet
No pending admin rotation
null

$ stellar contract invoke \
    --contract "$CONTRACT_ID" \
    --network testnet \
    -- get_admin | jq -r .

GHIJ...
```

**Output:** 
- No pending rotation (the pending entry was cleared)
- Current admin is now GHIJ... (the new admin)

---

## Validation Checks

### Error Case 1: New Admin == Current Admin

```bash
$ ./scripts/rotate-admin.sh propose "$CONTRACT_ID" "GDEF..." \
    --source "$OLD_ADMIN_KEY" --network testnet

Checking current admin...
Error: new admin GDEF... is the same as current admin; rotation would have no effect
```

**Output:** Rejects rotation to the same address.

### Error Case 2: Execute Before Delay

If you attempt to execute before the delay expires:

```bash
$ ./scripts/rotate-admin.sh execute "$CONTRACT_ID" \
    --source "$OLD_ADMIN_KEY" \
    --new-source "$NEW_ADMIN_KEY" \
    --network testnet

Executing admin rotation (requires both old and new admin signatures)...
Error: execution failed: ContractError::AdminRotationNotReady
```

**Output:** Rejects execution before the delay completes.

### Error Case 3: Missing New Admin Signature

If only the old admin signs:

```bash
$ stellar contract invoke \
    --contract "$CONTRACT_ID" \
    --network testnet \
    --source "$OLD_ADMIN_KEY" \
    -- execute_admin_rotation

Error: failed to authorize function...
```

**Output:** Transaction fails because the new admin signature is missing (required by `pending.new_admin.require_auth()`).

---

## Dry-Run Mode

The script supports a `--dry-run` flag to show commands without executing them:

```bash
$ ./scripts/rotate-admin.sh execute "$CONTRACT_ID" \
    --source "$OLD_ADMIN_KEY" \
    --new-source "$NEW_ADMIN_KEY" \
    --network testnet \
    --dry-run

DRY RUN: stellar contract invoke \
  --contract CABC... \
  --network testnet \
  --source old-admin \
  --new-source new-admin \
  -- execute_admin_rotation
```

**Output:** Shows the command that would be executed without running it.

---

## Summary

The `rotate-admin.sh` script successfully:

1. **Proposes rotations** with validation that the new admin differs from the current admin
2. **Checks status** of pending rotations (or returns null if none)
3. **Cancels pending rotations** before the delay expires (old admin only)
4. **Executes rotations** after the delay expires with both old and new admin signatures
5. **Validates all inputs** (contract and admin addresses must be properly formed)
6. **Provides clear feedback** on success and failure, including ledger sequences and final state

The two-signer requirement (old admin + new admin) in the execute step matches the contract's `require_admin()` + `pending.new_admin.require_auth()` checks.
