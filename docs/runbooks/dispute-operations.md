# Runbook: stuck Disputed questions and admin dispute resolution paths

**Use this when** an `arbiter-backend` operator faces a question stuck in `Disputed` status with no permissionless escape hatch, or when a question reaches a pending resolution that needs administrative intervention.

**Prerequisites:** You have admin access to the contract and can invoke `stellar contract invoke` with the admin key. You understand [SETTLEMENT_RACES.md](../SETTLEMENT_RACES.md) for safety guarantees.

**Related:** [refund-timeout-postmortem.md](refund-timeout-postmortem.md) covers timeout-driven refunds (for `Pending` questions). This runbook covers admin-only paths once a resolution attempt is in flight.

---

## 0. The three stuck-resolution scenarios

A question can reach one of two stuck-resolution states:

| State | Entry point | How it got there | Admin escape routes |
|---|---|---|---|
| **Disputed** | `escalate()` after first-quorum disagreement | First quorum voted; second quorum must decide | `escalate_resolve()` to run second quorum, **or** `admin_refund_disputed()` to refund |
| **ResolvedPending** + `disputed=true` | `resolve_challengeable()` → `post_challenge_bond()` → `dispute_resolve()` | Resolution in flight; challenger posted bond; admin flagged it disputed | `admin_override_resolution()` to override or refund |

### Disputed vs. ResolvedPending: quick lookup

```
         Pending        resolve_challengeable()
           │                     │
           ├─────────────────────┤
           │                     │
        refund()             ResolvedPending
        refund_timeout()      (dispute_window open)
          (permissionless)          │
                                    │ post_challenge_bond() [opens window]
                                    │ dispute_resolve() [admin flags it]
                                    │
                                    └──→ still ResolvedPending but disputed=true
                                         (challenger bond held)
                                         (admin must intervene)
                                    
escalate() on Pending               [alt path: second quorum]
   │                                   
   └──→ Disputed
        (first quorum verdict stored)
        (admin runs second quorum)
```

**Key distinction:** 
- **Disputed** = question was escalated (two-quorum flow). No funds in flight. Admin must decide final outcome.
- **ResolvedPending + disputed=true** = resolution was already proposed and bond posted. Funds staged for payout. Challenger bond held. Admin must override or finalize.

---

## 1. Diagnostic: which stuck state are you in?

### 1.1 Check question status and pending resolution

```sh
# View the question status and amount
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_question --question_id $ID

# Output includes: payer, amount, status (Pending|ResolvedPending|Disputed|Resolved|Refunded)
```

**What you're looking for:**
- Status is `Disputed` → go to §2 (escalation path).
- Status is `ResolvedPending` → check for disputed flag (§1.2) → go to §3 (resolution override path).

### 1.2 If ResolvedPending: check if disputed

```sh
# Check if dispute_resolve() was called on this pending resolution
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_pending_resolution --question_id $ID

# Output: { workers, losing_workers, dispute_deadline (ledger), disputed (bool) }
```

**Decision:**
- If `disputed: true` → go to §3 (admin_override_resolution).
- If `disputed: false` → this is a normal challengeable resolution. Wait for dispute window to close (see `dispute_deadline`), then `finalize_resolve()` will execute normally. This runbook does not apply.

### 1.3 If Disputed: check first-quorum verdict (optional diagnostic)

```sh
# View the first quorum's answer, stored when escalate() was called
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_escalated_question --question_id $ID

# Output: { first_workers (Vec), first_losing_workers (Vec) }
```

This tells you what the first quorum decided. The second quorum (via `escalate_resolve()`) can confirm or override it.

---

## 2. Escalation path: resolve a Disputed question

### Scenario
You are running the second quorum, and need to finalize a question that is in `Disputed` status (came from `escalate()` on first-quorum disagreement).

### 2.1 Gather second-quorum verdict

Obtain the list of workers and losing workers from your second quorum. You may:
- **Confirm** the first quorum: use the same `workers` and `losing_workers` lists from `get_escalated_question()`. The event will show `overturned: false`.
- **Override** the first quorum: use different lists. The event will show `overturned: true`.

**Example data prep:**
```sh
# Get the first quorum verdict (optional, to decide whether to confirm or override)
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_escalated_question --question_id $ID
# → { first_workers: [addr1, addr2], first_losing_workers: [addr3] }

# Prepare your second-quorum lists (comma-separated addresses):
WORKERS="addr1,addr2"
LOSING_WORKERS="addr3"
# Or override them:
WORKERS="addr1,addr2,addr4"  # added addr4 to winners
LOSING_WORKERS=""             # no losers this time
```

### 2.2 Call escalate_resolve()

This is the **only way to exit the Disputed state**. It runs the second quorum, processes payouts (fees, slashing, redirects), and moves the question to `Resolved`.

```sh
# Admin invokes escalate_resolve() with second-quorum verdict
stellar contract invoke \
  --id $CONTRACT \
  --source-account $ADMIN \
  --network $NET \
  -- escalate_resolve \
    --question_id $ID \
    --workers $WORKERS \
    --losing_workers $LOSING_WORKERS
```

**What happens:**
1. Contract validates the admin key.
2. Contract validates the workers and losing_workers lists (quorum size, no duplicates, no overlap).
3. Contract retrieves the first-quorum verdict from storage and compares it to your lists.
4. If different, `EscalationResolved { overturned: true }` is emitted. If the same, `overturned: false`.
5. Fees are deducted, workers in the final list receive their share, losing workers are slashed, platform receives fees and slashing pool.
6. `EscalatedQuestion` storage is cleaned up.
7. Question status changes to `Resolved` and the question is removed from pending lists.

### 2.3 Verify the resolution succeeded

```sh
# Confirm status changed to Resolved
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_question --question_id $ID
# → status should now be "Resolved"

# Check that escalation storage was cleaned up
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_escalated_question --question_id $ID
# → should return None (or empty)
```

### 2.4 Failure modes and recovery

| Error | Cause | Recovery |
|---|---|---|
| `QuestionNotDisputed` | Status is not `Disputed` (already resolved, or in wrong state). | Check §1 to confirm state. |
| `NoPendingResolution` | No `PendingResolution` or EscalatedQuestion stored (unexpected). | Likely data corruption; escalate to core team. |
| `InvalidQuorumSize` | `workers` list doesn't meet quorum requirements. | Adjust worker list to meet minimum and maximum. |
| `DuplicateWorker` or `WorkerInBothLists` | Same address in both `workers` and `losing_workers`. | Remove duplicates; ensure disjoint sets. |

---

## 3. Resolution override path: resolve a disputed ResolvedPending question

### Scenario
A resolution is in flight (`ResolvedPending` status), a challenger posted a bond within the dispute window, and you (the admin) called `dispute_resolve()` to flag it disputed. Now the bond is held in escrow and you must decide whether to override it, finalize it, or refund it.

### 3.1 Check the pending resolution details

```sh
# Get the proposed resolution and dispute deadline
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_pending_resolution --question_id $ID

# Output: { workers, losing_workers, dispute_deadline (ledger), disputed: true }
```

This tells you:
- The proposed `workers` and `losing_workers` from the original `resolve_challengeable()`.
- The `dispute_deadline` ledger: the last moment you can still call `admin_override_resolution()` or finalize it.
- The `disputed` flag is true (we confirmed this in §1.2).

### 3.2 Check the challenger bond

```sh
# View the bond posted by the challenger
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_challenger_bond --question_id $ID

# Output: { challenger (address), amount (i128) }
# Or: None if no bond was posted (shouldn't happen if disputed: true)
```

This tells you:
- Who posted the challenge.
- How much the bond is (typically 10% of question amount, minimum).

### 3.3 Choose your override action

You have three options:

**Option A: Confirm the original resolution (finalize it)**
- Wait until `current_ledger > dispute_deadline`, then call `finalize_resolve()`.
- The challenger bond is **forfeited** to the platform.
- Workers receive their share; losing workers are slashed.
- Question moves to `Resolved`.
- **Timing:** Cannot call during the dispute window (until `dispute_deadline + 1`).

**Option B: Override with a different resolution (admin_override_resolution with new workers)**
- Call `admin_override_resolution()` with new `workers` and `losing_workers` lists.
- The challenger bond is **returned** to the challenger.
- The *new* workers receive payouts; the *original* workers do not.
- Question moves to `Resolved`.
- **Timing:** Can call any time before contract pauses or is migrated.

**Option C: Override and refund the question (admin_override_resolution with empty workers)**
- Call `admin_override_resolution()` with `workers: []` and `losing_workers: []`.
- The challenger bond is **returned** to the challenger.
- The question amount is **refunded** to the payer (no worker payouts, no fees).
- Question moves to `Refunded`.
- **Timing:** Can call any time.

### 3.4 Confirm the override via admin_override_resolution()

This is the **only way to exit ResolvedPending + disputed status** before the dispute deadline expires. After the deadline, `finalize_resolve()` runs automatically (if no one has paused the contract).

#### 3.4a: Override with new workers (Option B)

```sh
# Admin decides the original resolution was wrong; supply corrected worker lists
stellar contract invoke \
  --id $CONTRACT \
  --source-account $ADMIN \
  --network $NET \
  -- admin_override_resolution \
    --question_id $ID \
    --workers $NEW_WORKERS \
    --losing_workers $NEW_LOSING_WORKERS
```

**Example:**
```sh
stellar contract invoke \
  --id $CONTRACT \
  --source-account $ADMIN \
  --network $NET \
  -- admin_override_resolution \
    --question_id 42 \
    --workers "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4" \
    --losing_workers ""
```

**What happens:**
1. Contract validates the admin key.
2. Contract loads the pending resolution (must have `disputed: true`).
3. Contract validates the new quorum lists.
4. Fees are deducted from the question amount, payouts calculated using the *new* lists.
5. The challenger bond is **returned** to `bond.challenger`.
6. `PendingResolution` and `ChallengerBond` are removed from storage.
7. Question status changes to `Resolved`.
8. `ChallengeBondSettled { returned: true }` and `QuestionResolved` events are emitted.

#### 3.4b: Override and refund (Option C)

```sh
# Admin decides to refund the entire question; leave workers and losing_workers empty
stellar contract invoke \
  --id $CONTRACT \
  --source-account $ADMIN \
  --network $NET \
  -- admin_override_resolution \
    --question_id $ID \
    --workers "" \
    --losing_workers ""
```

**What happens:**
1. Contract validates the admin key.
2. Contract loads the pending resolution (must have `disputed: true`).
3. The question amount is **refunded to the payer** in full.
4. No fees are deducted; no workers are credited.
5. The challenger bond is **returned** to `bond.challenger`.
6. `PendingResolution` and `ChallengerBond` are removed from storage.
7. Question status changes to `Refunded`.
8. `ChallengeBondSettled { returned: true }` and `QuestionRefunded` events are emitted.

### 3.5 Verify the override succeeded

```sh
# Confirm status changed
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_question --question_id $ID
# → status should be "Resolved" (Option B) or "Refunded" (Option C)

# Confirm PendingResolution and ChallengerBond were cleaned up
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_pending_resolution --question_id $ID
# → should return None (or empty)

stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_challenger_bond --question_id $ID
# → should return None (or empty)
```

### 3.6 Failure modes and recovery

| Error | Cause | Recovery |
|---|---|---|
| `NoPendingResolution` | No pending resolution exists, or it's not disputed. | Check §1.2 to confirm `disputed: true`. |
| `QuestionNotDisputed` | The pending resolution exists but `disputed: false`. | Use `finalize_resolve()` once dispute window closes instead. |
| `InvalidQuorumSize` | `workers` list doesn't meet quorum requirements (Option B). | Adjust worker list; or use Option C (empty lists) to refund. |
| `DuplicateWorker` or `WorkerInBothLists` | Same address in both lists (Option B). | Remove duplicates; ensure disjoint sets. |

---

## 4. Finalize path: allow automatic resolution after dispute window

### Scenario
A `ResolvedPending` question is marked `disputed: false`, and the dispute window has passed. The resolution should finalize automatically (or you can call `finalize_resolve()` to trigger it immediately).

**This is not a stuck dispute.** Use this runbook only if you need to understand what happens after a dispute window closes.

### 4.1 Verify the dispute window has closed

```sh
# Check the dispute window deadline
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_pending_resolution --question_id $ID

# Get current ledger sequence
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_question --question_id $ID
# (then separately check the network's current ledger via RPC or block explorer)
```

**Condition to finalize:** `current_ledger > dispute_deadline`.

The window is "dead" at `dispute_deadline`; finalization is valid only at `dispute_deadline + 1` onward.

### 4.2 Call finalize_resolve() (optional; can run permissionlessly)

```sh
# Anyone can call this once the dispute window closes. It is permissionless.
stellar contract invoke \
  --id $CONTRACT \
  --source-account $ANY \
  --network $NET \
  -- finalize_resolve --question_id $ID
```

**What happens:**
1. Contract validates that the dispute window has closed.
2. Contract validates that `disputed: false` (no admin flag).
3. Fees are deducted, workers receive payouts, losing workers are slashed.
4. If a challenger bond was posted, it is **forfeited** to the platform (not returned).
5. `PendingResolution` and `ChallengerBond` are removed from storage.
6. Question moves to `Resolved`.

### 4.3 Verify finalization succeeded

```sh
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_question --question_id $ID
# → status should be "Resolved"
```

---

## 5. Paused-contract behavior

### Questions stuck in Disputed

If the contract is paused (via a circuit breaker or admin pause):

| State | Paused? | What can you do? |
|---|---|---|
| `Disputed` | Yes | `escalate_resolve()` requires `require_not_paused()` and will fail. Admin must unpause to finalize. |
| `ResolvedPending + disputed=true` | Yes | `admin_override_resolution()` requires `require_not_paused()` and will fail. Admin must unpause to finalize. |
| `ResolvedPending + disputed=false` | Yes | `finalize_resolve()` requires `require_not_paused()` and will fail. Bond remains held until unpause. |

**Key point:** Pausing the contract freezes all dispute resolution paths. Any permissionless post-deadline finalization is blocked. Admin must unpause to unblock, or manually intervene by migrating storage to a new contract version.

---

## 6. Command checklist: common workflows

### Workflow A: Finalize a Disputed question (escalation path)

```sh
# 1. Verify status and first-quorum verdict
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_question --question_id $ID
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_escalated_question --question_id $ID

# 2. Run second quorum and prepare worker lists (can be same or different)
# WORKERS and LOSING_WORKERS come from your backend

# 3. Invoke escalate_resolve()
stellar contract invoke \
  --id $CONTRACT \
  --source-account $ADMIN \
  --network $NET \
  -- escalate_resolve \
    --question_id $ID \
    --workers $WORKERS \
    --losing_workers $LOSING_WORKERS

# 4. Verify resolution succeeded
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_question --question_id $ID
# → status should be "Resolved"
```

### Workflow B: Override a disputed ResolvedPending resolution (Option B: new workers)

```sh
# 1. Verify status and pending resolution
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_question --question_id $ID
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_pending_resolution --question_id $ID
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_challenger_bond --question_id $ID

# 2. Prepare corrected worker lists
# WORKERS and LOSING_WORKERS come from your override decision

# 3. Invoke admin_override_resolution() with new lists
stellar contract invoke \
  --id $CONTRACT \
  --source-account $ADMIN \
  --network $NET \
  -- admin_override_resolution \
    --question_id $ID \
    --workers $WORKERS \
    --losing_workers $LOSING_WORKERS

# 4. Verify override succeeded and bond was returned
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_question --question_id $ID
# → status should be "Resolved"

stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_challenger_bond --question_id $ID
# → should be None (bond returned to challenger)
```

### Workflow C: Override a disputed ResolvedPending resolution (Option C: refund)

```sh
# 1. Verify status and pending resolution
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_question --question_id $ID
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_pending_resolution --question_id $ID

# 2. Invoke admin_override_resolution() with empty lists (refund)
stellar contract invoke \
  --id $CONTRACT \
  --source-account $ADMIN \
  --network $NET \
  -- admin_override_resolution \
    --question_id $ID \
    --workers "" \
    --losing_workers ""

# 3. Verify refund succeeded and bond was returned
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_question --question_id $ID
# → status should be "Refunded"

stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_challenger_bond --question_id $ID
# → should be None (bond returned to challenger)
```

### Workflow D: Finalize after dispute window (normal path, no dispute flag)

```sh
# 1. Verify pending resolution and dispute deadline
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_pending_resolution --question_id $ID
# → should show disputed: false

# 2. Wait for current_ledger > dispute_deadline (or check that it already has)

# 3. Call finalize_resolve() (permissionless)
stellar contract invoke \
  --id $CONTRACT \
  --source-account $ANY \
  --network $NET \
  -- finalize_resolve --question_id $ID

# 4. Verify finalization succeeded
stellar contract invoke --id $CONTRACT --source-account $ADMIN --network $NET -- \
  get_question --question_id $ID
# → status should be "Resolved"
```

---

## 7. Escalation contacts

**When to escalate to the core development team:**

| Issue | Contact | Description |
|---|---|---|
| Data corruption or inconsistent state | #arbiter-incidents (Slack) | Multiple fields don't align (e.g., status is Disputed but no EscalatedQuestion). |
| Paused contract blocking dispute resolution | #arbiter-incidents or on-call | Contract is paused and admin cannot unpause; needs manual intervention or migration. |
| Unusual quorum validation failure | #arbiter-incidents | Workers list fails validation for unexpected reason (e.g., bad address format). |
| Lost or misplaced funds | security@arbiter.xyz | Potential loss of question amount, bond, or worker payouts. |

---

## 8. Summary of admin-only escape routes

| Path | Entry | Stuck State | Exit Call | Bond Fate | Payout |
|---|---|---|---|---|---|
| **Escalation** | `escalate()` on disagreement | `Disputed` | `escalate_resolve()` | (N/A) | Per second quorum |
| **Challenge override** | `resolve_challengeable()` + `post_challenge_bond()` + `dispute_resolve()` | `ResolvedPending + disputed` | `admin_override_resolution(workers)` | Returned | Per admin override |
| **Challenge refund** | (same) | (same) | `admin_override_resolution([])` | Returned | Payer gets refund |
| **Normal finalize** | `resolve_challengeable()` alone | `ResolvedPending` (no dispute) | `finalize_resolve()` after deadline | Forfeited | Per original resolution |

---

## Appendix: event signatures for monitoring

```
QuestionEscalated { question_id, first_workers, first_losing_workers }
EscalationResolved { question_id, overturned }
ResolutionDisputed { question_id }
ChallengeBondSettled { question_id, challenger, amount, returned }
QuestionResolved { question_id, worker_count, fee, total_slashed, bond_forfeited }
QuestionRefunded { question_id, payer, amount, via_timeout }
```

Filter contract events by `question_id` and timestamp to track the lifecycle of a disputed resolution.
