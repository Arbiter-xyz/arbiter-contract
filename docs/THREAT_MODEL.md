# Threat Model: Contract-Level Trust Boundaries

This document enumerates the privileged roles in the Arbiter contract, the assets they can affect, and the worst-case capabilities of each. It complements:

- [`SECURITY.md`](../SECURITY.md) — vulnerability disclosure policy.
- [`docs/economics/slashing-threat-model.md`](economics/slashing-threat-model.md) — economic analysis of `resolve()` slashing and collusion.

This document is **contract-level only**. It does not cover backend services, frontends, key management, or the economic security of slashing (see the out-of-scope list at the end).

Line links point at `src/lib.rs` on the commit this document was authored against; line numbers may drift as the file evolves — search for the referenced symbol if a link is stale.

---

## 1. Assets

| Asset | Where it lives | Who can move it |
| --- | --- | --- |
| **Escrowed question funds** | Per-question escrow balance | `resolve()`, `refund_timeout()`, `sweep_timeouts()` |
| **Prepaid balances** | Per-address prepaid ledger | Owner (`withdraw_prepaid`), debited by `ask()`/`post_*` |
| **Stakes — settled** | Per-worker settled stake | Worker (`unstake`), slashed by `resolve()` |
| **Stakes — warming** | Per-worker warming tranche | Matures over `WARMING_LEDGERS`; slashed by `resolve()` |
| **Stakes — unbonding** | Per-worker unbonding tranche | Matures over `UNBONDING_LEDGERS`; slashed by `resolve()` |
| **Owed balances** | Per-worker `Owed` | Credited by `resolve()`, withdrawn by worker, **locked as collateral by lending authority** |
| **Challenger bonds** | Per-challenge bond | Posted by challenger (`post_challenge_bond`), returned/slashed by `resolve()` |

---

## 2. Actors and Powers

### 2.1 Admin

The admin is the root privileged role. It is set at initialization and can be rotated.

| Power | Function(s) | Worst case | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| **Pause / unpause** | `pause`, `unpause` | Freeze all state transitions, trapping escrowed funds and stakes indefinitely | Pause is reversible by admin; no funds are moved while paused | **Accepted** — a malicious admin can grief availability but cannot steal funds directly |
| **Token allowlist** | `allow_token` / `disallow_token` | Allowlist a malicious token contract to enable reentrancy or drain via transfer hooks | Allowlist is admin-gated; disallowed tokens cannot be used in new questions | **Accepted** — admin is trusted to allowlist only vetted SAC/SEP-41 contracts; see §2.6 for token-contract risk |
| **Resolver assignment** | `set_resolver` | Point resolver at an attacker-controlled address to control all `resolve()` outcomes | Resolver is a single address; admin can rotate it | **Accepted** — admin is trusted; resolver powers are bounded by §2.2 |
| **Upgrade** | `upgrade` | Replace contract WASM with arbitrary logic, draining all assets | Gated by `UPGRADE_DELAY_LEDGERS` timelock so users can exit before an upgrade lands | **Accepted** — timelock gives an exit window; no on-chain veto |
| **Dispute override** | `override_dispute` (admin path) | Reverse a resolver decision to favor a colluding party | Admin override is logged/emitted; resolver-or-admin auth check (§2.2) | **Accepted** — admin is trusted; see `docs/economics/slashing-threat-model.md` for collusion economics |
| **Admin rotation** | `set_admin` | Transfer admin to an attacker | Requires current admin auth | **Accepted** — key compromise is out of scope (§5) |

> **Auth semantics note:** `resolve()` accepts a call from **either** the configured resolver **or** the admin. When a resolver is set (`DataKey::Resolver` present), the resolver's auth is required and the admin is **not** required — the resolver alone can resolve. See [`src/lib.rs`](../src/lib.rs) around the resolver-or-admin check (`#105`).

### 2.2 Resolver

| Power | Function(s) | Worst case | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| **Resolve questions** | `resolve`, `resolve_by_consensus` | Resolve in favor of a colluding worker/challenger, slashing honest stakes and misdirecting escrow | Slashing economics analyzed in `docs/economics/slashing-threat-model.md`; admin can override disputes and rotate resolver | **Accepted** — economic security covered by slashing threat model; admin override is the circuit breaker |
| **Consensus resolution** | `resolve_by_consensus` | Bias consensus outcome | Consensus requires multiple independent attestations | **Accepted** — see slashing threat model |

### 2.3 Lending Authority

| Power | Function(s) | Worst case | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| **Lock worker Owed as collateral** | `lock_owed` (lien primitive, `#92`) | Lock a worker's entire `Owed` balance, preventing withdrawal; lock is a **fixed amount**, not a percentage, so later `resolve()` credits are not automatically locked | Lock is a fixed amount; no liquidation logic and no price oracle in scope | **Accepted** — lending authority is trusted; no liquidation means no forced seizure. See [`src/lib.rs`](../src/lib.rs) around the `#92` owed-as-collateral block |

### 2.4 KYC Attestor

| Power | Function(s) | Worst case | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| **Attest KYC status** | `attest_kyc` (attestor-gated) | Attest a non-KYC'd address to bypass gating, or refuse to attest to block honest users | Attestor is a single configured address; attestation is per-address | **Accepted** — attestor is trusted; gating is a compliance control, not a fund-safety control |

### 2.5 Migration Source / Target

| Power | Function(s) | Worst case | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| **Migrate state** | `migrate` (source/target gated) | Import malicious or inconsistent state from a migration source, corrupting balances | Migration is a one-shot, source-gated operation; target state is validated on import | **Accepted** — migration source is trusted; migration is an operational, admin-coordinated step |

### 2.6 Token Contracts (SAC / SEP-41)

| Power | Function(s) | Worst case | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| **Reentrancy via transfer hooks** | Any token transfer path (`ask`, `post_*`, `resolve`, withdrawals) | A non-default SAC/SEP-41 token with a malicious `transfer`/`transfer_from` reenters the contract mid-operation, double-spending or corrupting balances | Token allowlist (§2.1) restricts which token contracts can be used; reentrancy guards on state-mutating paths | **Open — `#378`** — reentrancy hardening for non-default SAC/SEP-41 tokens is tracked in issue `#378` |

### 2.7 Permissionless Callers

These functions require **no privileged auth** — any address can call them. They are designed to be safe under adversarial invocation, but they are DoS surfaces.

| Function | Purpose | Worst case | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| `refund_timeout` | Refund escrow after a question times out | Spam calls to force state churn | Idempotent; only refunds after timeout elapses | **Accepted** |
| `sweep_timeouts` | Batch-sweep expired questions | Unbounded batch → out-of-gas / DoS | Batch size bounded by caller-supplied slice; caller pays gas | **Open — `#401`** — unbounded batch DoS tracked in issue `#401` |
| `post_challenge_bond` | Post a challenger bond | Spam bonds to grief | Bond is escrowed and returned/slashed by `resolve()` | **Accepted** |
| `touch` | Refresh/liveness touch | Spam to inflate state | Idempotent, no fund movement | **Accepted** |
| `touch_question` | Refresh a question's liveness | Spam per question | Idempotent, no fund movement | **Accepted** |
| `touch_asset` | Refresh an asset's liveness | Spam per asset | Idempotent, no fund movement | **Accepted** |

---

## 3. Permissionless-Path DoS

Permissionless entry points are the primary availability attack surface. Two classes are called out:

1. **Unbounded batches (`#401`).** `sweep_timeouts` (and any batch-style permissionless sweep) accepts a caller-supplied slice. A large slice can exceed the ledger's compute/read limits, causing the transaction to fail — but because the caller pays gas and the operation is idempotent, this is a griefing/availability concern rather than a fund-safety one. Tracked in **`#401`**.
2. **Warming tranches.** Stakes move through warming → settled → unbonding tranches. Permissionless `touch*` calls can advance liveness but cannot skip tranche maturity; the maturity windows (`WARMING_LEDGERS`, `UNBONDING_LEDGERS`) bound how fast stake can be slashed or withdrawn. No open issue; **accepted** as bounded by design.

---

## 4. Function-to-Actor Coverage

Every function guarded by something other than the caller's own `require_auth` is listed below under its governing actor:

- **Admin:** `pause`, `unpause`, `allow_token`, `disallow_token`, `set_resolver`, `upgrade`, `override_dispute`, `set_admin`
- **Resolver (or admin):** `resolve`, `resolve_by_consensus`
- **Lending authority:** `lock_owed`
- **KYC attestor:** `attest_kyc`
- **Migration source/target:** `migrate`
- **Token contracts (indirect):** all transfer paths, subject to allowlist and `#378`
- **Permissionless:** `refund_timeout`, `sweep_timeouts`, `post_challenge_bond`, `touch`, `touch_question`, `touch_asset`

---

## 5. Out of Scope

The following are explicitly **not** covered by this threat model:

- **Backend services** — indexing, relaying, off-chain attestation infrastructure.
- **Frontend / wallet** — UI spoofing, phishing, client-side key handling.
- **Compromised admin key** — key management and operational security of the admin, resolver, lending authority, KYC attestor, and migration keys are assumed trusted; compromise is an operational incident, not a contract vulnerability.
- **Slashing economics and collusion** — covered by [`docs/economics/slashing-threat-model.md`](economics/slashing-threat-model.md).
- **Liquidation / price oracles** — explicitly out of scope per `#92`; the contract provides only the lock/lien primitive.
- **Token contract correctness** — the allowlist assumes vetted SAC/SEP-41 contracts; malicious token behavior beyond reentrancy (`#378`) is out of scope.
- **Ledger / Stellar network-level attacks** — consensus, validator, and network liveness are assumed sound.

---

## 6. Open Issues Referenced

| Issue | Topic |
| --- | --- |
| `#378` | Reentrancy hardening for non-default SAC/SEP-41 token contracts |
| `#401` | Unbounded batch DoS on permissionless sweep paths |
| `#92` | Owed-as-collateral lock/lien primitive (no liquidation, no oracle) |
| `#105` | Resolver-or-admin auth semantics for `resolve()` |