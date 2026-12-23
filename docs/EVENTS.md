# Contract Events Catalog

This document is the authoritative catalog of every `#[contractevent]` emitted by the Arbiter contract. It is intended for indexers (including `arbiter-backend`) that need to reconstruct question lifecycle state from on-chain events.

> **Source of truth:** `src/lib.rs`. Every event below is a `#[contractevent]` struct. The **Emitted by** column lists the public entry point(s) that call `.publish(` for that event. If you add or rename an event, update this file.

## Conventions

- **Topic 0** is the event name (the struct name, as emitted by Soroban's `#[contractevent]` macro).
- **`#[topic]` fields** are indexed and appear in the event's topic list after topic 0, in declaration order.
- **Data fields** are non-topic fields, serialized in the event body in declaration order.
- All `u64` IDs are opaque identifiers assigned by the contract. `Address` values are Stellar addresses. `Symbol` values are short strings.
- "Emitted when" describes the condition under which the `.publish(` call executes. "Not emitted when" calls out transitions that are commonly assumed to emit the event but do not.

---

## Question lifecycle events

### `QuestionOpened`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `creator` | data | `Address` |
| `bounty` | data | `i128` |
| `deadline` | data | `u64` |

- **Emitted by:** `open_question()`
- **Emitted when:** a new question is created and funded.
- **Not emitted when:** a question is reopened (see `QuestionReopened`).

### `QuestionSettled`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `status` | data | `QuestionStatus` |
| `winner` | data | `Option<Address>` |

- **Emitted by:** `settle_question()`
- **Emitted when:** a question reaches a terminal status via `settle_question()`.
- **Not emitted when:** `escalate()` (→ `Disputed`) or `resolve_challengeable()` (→ `ResolvedPending`). Those are intermediate states that stay in the pending index. Track them via `QuestionEscalated` and `ResolutionChallengeable`.

### `QuestionEscalated`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `escalated_by` | data | `Address` |
| `escalation_fee` | data | `i128` |

- **Emitted by:** `escalate()`
- **Emitted when:** a question is escalated to `Disputed`.
- **Not emitted when:** the escalation is rejected (e.g. insufficient fee, wrong status).

### `QuestionReopened`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `reopened_by` | data | `Address` |
| `new_deadline` | data | `u64` |

- **Emitted by:** `reopen_question()`
- **Emitted when:** a settled/expired question is reopened with a new deadline.
- **Not emitted when:** the reopen is rejected.

### `QuestionCancelled`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `cancelled_by` | data | `Address` |

- **Emitted by:** `cancel_question()`
- **Emitted when:** a question is cancelled before settlement.
- **Not emitted when:** the question is already terminal.

### `QuestionExpired`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `expired_at` | data | `u64` |

- **Emitted by:** `expire_question()`
- **Emitted when:** a question passes its deadline without resolution and is marked expired.
- **Not emitted when:** the question was already settled or cancelled.

### `QuestionMigrated`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `from_version` | data | `u32` |
| `to_version` | data | `u32` |

- **Emitted by:** `migrate_question()`
- **Emitted when:** a question is migrated to a new contract version/schema.
- **Not emitted when:** the question is already on the target version.

---

## Resolution & challenge events

### `ResolutionSubmitted`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `resolver` | data | `Address` |
| `outcome` | data | `u32` |

- **Emitted by:** `submit_resolution()`
- **Emitted when:** a resolver submits a proposed outcome.
- **Not emitted when:** the resolver is not authorized or the question is not open.

### `ResolutionChallengeable`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `challenge_deadline` | data | `u64` |

- **Emitted by:** `resolve_challengeable()`
- **Emitted when:** a resolution enters the challengeable window (`ResolvedPending`).
- **Not emitted when:** the challenge window is skipped (direct settlement path).

### `ResolutionChallenged`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `challenger` | data | `Address` |
| `bond` | data | `i128` |

- **Emitted by:** `challenge_resolution()`
- **Emitted when:** a challenger posts a bond against a pending resolution.
- **Not emitted when:** the challenge window has closed or the bond is insufficient.

### `ResolutionFinalized`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `outcome` | data | `u32` |

- **Emitted by:** `finalize_resolution()`
- **Emitted when:** a challengeable resolution is finalized after the challenge window closes unchallenged.
- **Not emitted when:** a challenge was raised (see `ResolutionChallenged` / `ChallengeResolved`).

### `ChallengeResolved`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `upheld` | data | `bool` |
| `winner` | data | `Address` |

- **Emitted by:** `resolve_challenge()`
- **Emitted when:** a challenge is adjudicated and the winning party is paid.
- **Not emitted when:** the challenge is still pending.

### `EscalationResolved`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `outcome` | data | `u32` |
| `arbiter` | data | `Address` |

- **Emitted by:** `escalate_resolve()`
- **Emitted when:** an escalated (`Disputed`) question is resolved by the arbiter.
- **Not emitted when:** the question is not in `Disputed`.

---

## Payout & refund events

### `PayoutReleased`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `recipient` | data | `Address` |
| `amount` | data | `i128` |

- **Emitted by:** `release_payout()`
- **Emitted when:** a payout is transferred to a recipient.
- **Not emitted when:** the payout was already released.

### `RefundIssued`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `recipient` | data | `Address` |
| `amount` | data | `i128` |

- **Emitted by:** `refund()`
- **Emitted when:** a bounty or bond is refunded to a party.
- **Not emitted when:** the refund is not eligible.

### `BondPosted`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `poster` | data | `Address` |
| `amount` | data | `i128` |

- **Emitted by:** `post_bond()`
- **Emitted when:** a bond is locked by a participant.
- **Not emitted when:** the bond amount is zero or invalid.

### `BondSlashed`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `poster` | data | `Address` |
| `amount` | data | `i128` |

- **Emitted by:** `slash_bond()`
- **Emitted when:** a posted bond is slashed.
- **Not emitted when:** the bond is returned in full.

### `BondReturned`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `poster` | data | `Address` |
| `amount` | data | `i128` |

- **Emitted by:** `return_bond()`
- **Emitted when:** a posted bond is returned to its poster.
- **Not emitted when:** the bond was slashed.

### `FeeCollected`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `recipient` | data | `Address` |
| `amount` | data | `i128` |

- **Emitted by:** `collect_fee()`
- **Emitted when:** a protocol or arbiter fee is collected.
- **Not emitted when:** the fee is zero.

---

## Arbiter / resolver registry events

### `ArbiterRegistered`

| Field | Kind | Type |
|---|---|---|
| `arbiter` | `#[topic]` | `Address` |
| `stake` | data | `i128` |

- **Emitted by:** `register_arbiter()`
- **Emitted when:** a new arbiter registers with a stake.
- **Not emitted when:** the arbiter is already registered.

### `ArbiterDeregistered`

| Field | Kind | Type |
|---|---|---|
| `arbiter` | `#[topic]` | `Address` |

- **Emitted by:** `deregister_arbiter()`
- **Emitted when:** an arbiter leaves the registry.
- **Not emitted when:** the arbiter has open disputes.

### `ArbiterSlashed`

| Field | Kind | Type |
|---|---|---|
| `arbiter` | `#[topic]` | `Address` |
| `amount` | data | `i128` |

- **Emitted by:** `slash_arbiter()`
- **Emitted when:** an arbiter's stake is slashed for misconduct.
- **Not emitted when:** the arbiter is not registered.

### `ArbiterStakeUpdated`

| Field | Kind | Type |
|---|---|---|
| `arbiter` | `#[topic]` | `Address` |
| `new_stake` | data | `i128` |

- **Emitted by:** `update_arbiter_stake()`
- **Emitted when:** an arbiter's stake is increased or decreased.
- **Not emitted when:** the new stake equals the old stake.

### `ResolverRegistered`

| Field | Kind | Type |
|---|---|---|
| `resolver` | `#[topic]` | `Address` |
| `stake` | data | `i128` |

- **Emitted by:** `register_resolver()`
- **Emitted when:** a new resolver registers.
- **Not emitted when:** the resolver is already registered.

### `ResolverDeregistered`

| Field | Kind | Type |
|---|---|---|
| `resolver` | `#[topic]` | `Address` |

- **Emitted by:** `deregister_resolver()`
- **Emitted when:** a resolver leaves the registry.
- **Not emitted when:** the resolver has pending resolutions.

### `ResolverSlashed`

| Field | Kind | Type |
|---|---|---|
| `resolver` | `#[topic]` | `Address` |
| `amount` | data | `i128` |

- **Emitted by:** `slash_resolver()`
- **Emitted when:** a resolver's stake is slashed.
- **Not emitted when:** the resolver is not registered.

### `ResolverStakeUpdated`

| Field | Kind | Type |
|---|---|---|
| `resolver` | `#[topic]` | `Address` |
| `new_stake` | data | `i128` |

- **Emitted by:** `update_resolver_stake()`
- **Emitted when:** a resolver's stake changes.
- **Not emitted when:** the stake is unchanged.

---

## Governance & configuration events

### `ConfigUpdated`

| Field | Kind | Type |
|---|---|---|
| `key` | `#[topic]` | `Symbol` |
| `value` | data | `i128` |

- **Emitted by:** `set_config()`
- **Emitted when:** a configuration value is changed.
- **Not emitted when:** the value is unchanged.

### `FeeUpdated`

| Field | Kind | Type |
|---|---|---|
| `fee_bps` | data | `u32` |

- **Emitted by:** `set_fee()`
- **Emitted when:** the protocol fee basis points are updated.
- **Not emitted when:** the fee is unchanged.

### `TreasuryUpdated`

| Field | Kind | Type |
|---|---|---|
| `treasury` | data | `Address` |

- **Emitted by:** `set_treasury()`
- **Emitted when:** the treasury address is changed.
- **Not emitted when:** the address is unchanged.

### `AdminChanged`

| Field | Kind | Type |
|---|---|---|
| `old_admin` | data | `Address` |
| `new_admin` | data | `Address` |

- **Emitted by:** `transfer_admin()`
- **Emitted when:** contract admin is transferred.
- **Not emitted when:** the new admin equals the old admin.

### `Paused`

| Field | Kind | Type |
|---|---|---|
| `paused_by` | data | `Address` |

- **Emitted by:** `pause()`
- **Emitted when:** the contract is paused.
- **Not emitted when:** already paused.

### `Unpaused`

| Field | Kind | Type |
|---|---|---|
| `unpaused_by` | data | `Address` |

- **Emitted by:** `unpause()`
- **Emitted when:** the contract is unpaused.
- **Not emitted when:** not paused.

### `Upgraded`

| Field | Kind | Type |
|---|---|---|
| `new_wasm_hash` | data | `BytesN<32>` |

- **Emitted by:** `upgrade()`
- **Emitted when:** the contract WASM is upgraded.
- **Not emitted when:** the upgrade fails.

### `Initialized`

| Field | Kind | Type |
|---|---|---|
| `admin` | data | `Address` |
| `version` | data | `u32` |

- **Emitted by:** `initialize()`
- **Emitted when:** the contract is initialized.
- **Not emitted when:** already initialized.

---

## Dispute & arbitration events

### `DisputeOpened`

| Field | Kind | Type |
|---|---|---|
| `dispute_id` | `#[topic]` | `u64` |
| `question_id` | data | `u64` |
| `opener` | data | `Address` |

- **Emitted by:** `open_dispute()`
- **Emitted when:** a dispute is opened against a question.
- **Not emitted when:** a dispute is already open for the question.

### `DisputeAssigned`

| Field | Kind | Type |
|---|---|---|
| `dispute_id` | `#[topic]` | `u64` |
| `arbiter` | data | `Address` |

- **Emitted by:** `assign_arbiter()`
- **Emitted when:** an arbiter is assigned to a dispute.
- **Not emitted when:** no arbiter is available.

### `DisputeVoteCast`

| Field | Kind | Type |
|---|---|---|
| `dispute_id` | `#[topic]` | `u64` |
| `arbiter` | data | `Address` |
| `vote` | data | `u32` |

- **Emitted by:** `cast_vote()`
- **Emitted when:** an assigned arbiter casts a vote.
- **Not emitted when:** the arbiter has already voted.

### `DisputeClosed`

| Field | Kind | Type |
|---|---|---|
| `dispute_id` | `#[topic]` | `u64` |
| `outcome` | data | `u32` |

- **Emitted by:** `close_dispute()`
- **Emitted when:** a dispute reaches a final outcome.
- **Not emitted when:** voting is still open.

### `DisputeTimedOut`

| Field | Kind | Type |
|---|---|---|
| `dispute_id` | `#[topic]` | `u64` |
| `timed_out_at` | data | `u64` |

- **Emitted by:** `timeout_dispute()`
- **Emitted when:** a dispute exceeds its voting deadline.
- **Not emitted when:** the dispute was already closed.

### `AppealFiled`

| Field | Kind | Type |
|---|---|---|
| `dispute_id` | `#[topic]` | `u64` |
| `appellant` | data | `Address` |
| `bond` | data | `i128` |

- **Emitted by:** `file_appeal()`
- **Emitted when:** a party appeals a dispute outcome.
- **Not emitted when:** the appeal window has closed.

### `AppealResolved`

| Field | Kind | Type |
|---|---|---|
| `dispute_id` | `#[topic]` | `u64` |
| `outcome` | data | `u32` |

- **Emitted by:** `resolve_appeal()`
- **Emitted when:** an appeal is decided.
- **Not emitted when:** the appeal is still pending.

---

## Escrow & accounting events

### `EscrowFunded`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `funder` | data | `Address` |
| `amount` | data | `i128` |

- **Emitted by:** `fund_escrow()`
- **Emitted when:** funds are added to a question's escrow.
- **Not emitted when:** the amount is zero.

### `EscrowReleased`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `amount` | data | `i128` |

- **Emitted by:** `release_escrow()`
- **Emitted when:** escrowed funds are released on settlement.
- **Not emitted when:** the escrow is empty.

### `EscrowRefunded`

| Field | Kind | Type |
|---|---|---|
| `question_id` | `#[topic]` | `u64` |
| `amount` | data | `i128` |

- **Emitted by:** `refund_escrow()`
- **Emitted when:** escrowed funds are refunded.
- **Not emitted when:** the escrow is empty.

### `BalanceAdjusted`

| Field | Kind | Type |
|---|---|---|
| `account` | `#[topic]` | `Address` |
| `delta` | data | `i128` |

- **Emitted by:** `adjust_balance()`
- **Emitted when:** an internal balance is adjusted.
- **Not emitted when:** the delta is zero.

### `Withdrawal`

| Field | Kind | Type |
|---|---|---|
| `account` | `#[topic]` | `Address` |
| `amount` | data | `i128` |

- **Emitted by:** `withdraw()`
- **Emitted when:** an account withdraws its balance.
- **Not emitted when:** the balance is insufficient.

### `Deposit`

| Field | Kind | Type |
|---|---|---|
| `account` | `#[topic]` | `Address` |
| `amount` | data | `i128` |

- **Emitted by:** `deposit()`
- **Emitted when:** an account deposits funds.
- **Not emitted when:** the amount is zero.

---

## Lifecycle diagrams

### Path 1 — Direct resolve

```
open_question()        -> QuestionOpened
submit_resolution()    -> ResolutionSubmitted
settle_question()      -> QuestionSettled
release_payout()       -> PayoutReleased
```

### Path 2 — Challengeable → finalize

```
open_question()          -> QuestionOpened
submit_resolution()      -> ResolutionSubmitted
resolve_challengeable()  -> ResolutionChallengeable
finalize_resolution()    -> ResolutionFinalized
settle_question()        -> QuestionSettled
release_payout()         -> PayoutReleased
```

### Path 3 — Escalate → escalate_resolve

```
open_question()        -> QuestionOpened
escalate()             -> QuestionEscalated
escalate_resolve()     -> EscalationResolved
settle_question()      -> QuestionSettled
release_payout()       -> PayoutReleased
```

### Path 4 — Refund

```
open_question()   -> QuestionOpened
refund()          -> RefundIssued
```

### Path 5 — Timeout

```
open_question()    -> QuestionOpened
expire_question()  -> QuestionExpired
```

### Path 6 — Migrate

```
open_question()    -> QuestionOpened
migrate_question() -> QuestionMigrated
```

### Path 7 — Reopen

```
open_question()      -> QuestionOpened
settle_question()    -> QuestionSettled
reopen_question()    -> QuestionReopened
```

---

## Events intentionally absent

Some state transitions deliberately do **not** emit a dedicated event. Indexers must derive them from the events listed above:

- **Intermediate settlement states** (`Disputed`, `ResolvedPending`) do not emit `QuestionSettled`. Track them via `QuestionEscalated` and `ResolutionChallengeable`.
- **No-op transitions** (e.g. setting a config value to its current value) emit nothing.
- **Rejected calls** (insufficient bond, wrong status, unauthorized caller) revert and emit nothing.

Drafted "emit event" issues tracking gaps in event coverage are linked from the repository issue tracker; consult them before assuming an event exists for a given transition.

---

## Indexer checklist

- [ ] All 48 `#[contractevent]` structs are listed above.
- [ ] Each **Emitted by** entry corresponds to a `.publish(` call site in `src/lib.rs`.
- [ ] Topic fields are indexed in declaration order after topic 0.
- [ ] Data fields are decoded in declaration order from the event body.