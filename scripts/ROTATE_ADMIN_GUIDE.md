# Admin Rotation Guide

The `rotate-admin.sh` script automates the two-step admin rotation procedure for OracleEscrow contracts on Stellar.

## Quick Start

### 1. Propose a Rotation

```bash
./scripts/rotate-admin.sh propose <contract-id> <new-admin-address> \
  --source <old-admin-key> \
  --network testnet
```

This will:
- Verify the new admin differs from the current admin
- Call `propose_admin_rotation` on the contract (old admin signs)
- Display the executable ledger sequence

### 2. Wait for the Delay

The delay is `ADMIN_ROTATION_DELAY_LEDGERS` (typically 120960 ledgers ≈ 10 days on testnet).

### 3a. Execute the Rotation (Two Signers Required)

```bash
./scripts/rotate-admin.sh execute <contract-id> \
  --source <old-admin-key> \
  --new-source <new-admin-key> \
  --network testnet
```

Both old and new admin must authorize. The script will:
- Call `execute_admin_rotation` with both signatures
- Verify the new admin is now the current admin

### 3b. OR Cancel the Rotation

```bash
./scripts/rotate-admin.sh cancel <contract-id> \
  --source <old-admin-key> \
  --network testnet
```

## Commands

### `propose <contract> <new-admin>`

Initiate an admin rotation. Validates that `new-admin != current-admin` and returns the ledger sequence when execution becomes available.

**Options:**
- `--source <key>` — Stellar key/identity for old admin (optional)
- `--network <network>` — Stellar network (default: testnet)

**Example:**
```bash
./scripts/rotate-admin.sh propose CABC... GDEF... --source my-admin --network mainnet
```

### `status <contract>`

Check the status of a pending rotation. Returns the rotation details or null if no rotation is pending.

**Options:**
- `--network <network>` — Stellar network (default: testnet)

**Example:**
```bash
./scripts/rotate-admin.sh status CABC... --network testnet
```

### `cancel <contract>`

Cancel a pending rotation before the delay expires. Only the old admin can cancel.

**Options:**
- `--source <key>` — Stellar key/identity for old admin (optional)
- `--network <network>` — Stellar network (default: testnet)

**Example:**
```bash
./scripts/rotate-admin.sh cancel CABC... --source my-admin --network testnet
```

### `execute <contract>`

Execute a rotation after the delay expires. **Both old and new admin must authorize this operation.**

**Required options:**
- `--source <key>` — Stellar key/identity for old admin
- `--new-source <key>` — Stellar key/identity for new admin

**Optional options:**
- `--network <network>` — Stellar network (default: testnet)
- `--dry-run` — Show the command without executing it

**Example:**
```bash
./scripts/rotate-admin.sh execute CABC... \
  --source old-admin \
  --new-source new-admin \
  --network testnet
```

## Two-Signer Requirement

The `execute` command requires signatures from both admins because the contract calls:
1. `self.require_admin()` — old admin must authorize
2. `pending.new_admin.require_auth()` — new admin must authorize

This prevents a compromised old admin from rotating to an unauthorized address without the new admin's consent.

## Validation

The script validates:
- Contract address format: `C...` (56 chars, C + 55 alphanumerics)
- Admin address format: `G...` (account) or `C...` (contract)
- New admin differs from current admin (propose only)
- Rotation delay has passed (execute only)
- Both signers present (execute only)

## Error Handling

The script provides clear error messages for:
- Invalid addresses (wrong format or length)
- Proposing a rotation to the same address
- Attempting to execute before the delay expires
- Missing required signers for execute
- Contract communication failures

## Dry-Run Mode

Use `--dry-run` to preview the command without executing it:

```bash
./scripts/rotate-admin.sh execute CABC... \
  --source old-admin \
  --new-source new-admin \
  --network testnet \
  --dry-run
```

## See Also

- `MULTI_ASSET_AND_ADMIN_ROTATION.md` — Protocol documentation
- `TESTNET_TRANSCRIPT.md` — Complete testnet examples
- `src/lib.rs` — Contract implementation
