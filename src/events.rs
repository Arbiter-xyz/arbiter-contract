use soroban_sdk::{contractevent, Address, BytesN};

/// `question_opened` topics: question_id; data: payer, token, amount,
/// created_at, timeout_ledgers. Emitted whenever a question becomes Pending
/// — by submit(), charge(), or import_question() on a migration target.
/// Together with QuestionSettled this lets an off-chain indexer rebuild the
/// pending set without calling list_pending().
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionOpened {
    #[topic]
    pub question_id: u64,
    pub payer: Address,
    pub token: Address,
    pub amount: i128,
    pub created_at: u32,
    pub timeout_ledgers: u32,
}
/// Emitted when a question reaches a terminal status via settle_question().
/// Not emitted by escalate() (-> Disputed) or resolve_challengeable()
/// (-> ResolvedPending): those are intermediate states that stay in the
/// pending index. Track them via QuestionEscalated and ResolutionChallengeable.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionSettled {
    #[topic]
    pub question_id: u64,
    pub status: Status,
}
/// `question_resolved` topics: question_id; data: worker_count, fee,
/// total_slashed, bond_forfeited.
///
/// #192: `total_slashed` is worker-stake slashing only. A forfeited
/// challenger bond (finalize_resolve(), spurious challenge) is reported
/// separately in `bond_forfeited` rather than folded into `total_slashed`,
/// since an off-chain indexer trusting `total_slashed` to mean
/// "worker-stake slashed" would otherwise over-count whenever a bond is
/// forfeited in the same call. `bond_forfeited` is 0 for every resolution
/// path that doesn't involve a challenger bond.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionResolved {
    #[topic]
    pub question_id: u64,
    pub worker_count: u32,
    pub fee: i128,
    pub total_slashed: i128,
    pub bond_forfeited: i128,
}
/// `basket_leg_settled` topics: question_id; data: token, amount, fee,
/// total_slashed. #30: emitted once per leg of a basket question, in
/// addition to (not instead of) the top-level QuestionResolved/
/// QuestionRefunded event, since a basket's per-leg fee/slash figures
/// can't be collapsed into QuestionResolved's single fee/total_slashed
/// fields without losing which asset they came from.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasketLegSettled {
    #[topic]
    pub question_id: u64,
    pub token: Address,
    pub amount: i128,
    pub fee: i128,
    pub total_slashed: i128,
}
/// `worker_credited` topics: question_id, worker; data: amount. Emitted by
/// resolve()/resolve_by_consensus() for each matching worker's base share
/// plus redistributed-slash cut, alongside the credit_owed() call itself.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerCredited {
    #[topic]
    pub question_id: u64,
    #[topic]
    pub worker: Address,
    pub amount: i128,
}
/// Issue #59: on-chain answer notarization.
///
/// `question_notarized` topics: question_id; data: answer_hash.
/// Emitted by `resolve()` at the moment a question moves to `Resolved`.
/// The caller (trusted admin) supplies `answer_hash` — a SHA-256 (or
/// equivalent) digest of the canonical question + consensus-answer text.
/// Anyone who holds the original question/answer text can recompute the
/// hash and independently confirm it matches what was settled on-chain.
/// No full text is stored on-chain (see issue #56 for that discussion).
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionNotarized {
    #[topic]
    pub question_id: u64,
    pub answer_hash: BytesN<32>,
}
/// `worker_slashed` topics: question_id, worker; data: amount.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerSlashed {
    #[topic]
    pub question_id: u64,
    #[topic]
    pub worker: Address,
    pub amount: i128,
}
/// `question_refunded` topics: question_id; data: payer, amount, via_timeout.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionRefunded {
    #[topic]
    pub question_id: u64,
    pub payer: Address,
    pub amount: i128,
    pub via_timeout: bool,
}
/// `unstake_completed` topics: worker, token; data: amount paid out.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnstakeCompleted {
    #[topic]
    pub worker: Address,
    #[topic]
    pub token: Address,
    pub amount: i128,
}
/// `stake_changed` topics: worker, token; data: signed amount, new_total.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StakeChanged {
    #[topic]
    pub worker: Address,
    #[topic]
    pub token: Address,
    pub amount: i128,
    pub new_total: i128,
}
/// `worker_paid` topics: worker; data: recipient, token, amount.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerPaid {
    #[topic]
    pub worker: Address,
    pub recipient: Address,
    pub token: Address,
    pub amount: i128,
}
/// `prepaid_balance_changed` topics: payer, token; data: signed amount,
/// new_total.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrepaidBalanceChanged {
    #[topic]
    pub payer: Address,
    #[topic]
    pub token: Address,
    pub amount: i128,
    pub new_total: i128,
}
/// `upgrade_proposed` data: wasm_hash, executable_at. See propose_upgrade().
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpgradeProposed {
    pub wasm_hash: BytesN<32>,
    pub executable_at: u32,
}
/// `upgrade_cancelled` data: wasm_hash. See cancel_upgrade().
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpgradeCancelled {
    pub wasm_hash: BytesN<32>,
}
/// `upgrade_executed` data: wasm_hash. See execute_upgrade().
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpgradeExecuted {
    pub wasm_hash: BytesN<32>,
}
/// `admin_rotated` topics: old_admin, new_admin; data: empty.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdminRotated {
    #[topic]
    pub old_admin: Address,
    #[topic]
    pub new_admin: Address,
}
/// `timeout_ledgers_changed` data: old_timeout_ledgers, new_timeout_ledgers.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeoutLedgersChanged {
    pub old_timeout_ledgers: u32,
    pub new_timeout_ledgers: u32,
}
/// #109 `paused_changed` data: paused. Emitted by set_paused() so an
/// indexer (and payers) see the circuit breaker trip or reset on-chain.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PausedChanged {
    pub paused: bool,
}
/// Emitted on the SOURCE contract for each question migrate_pending() moves.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionMigrated {
    #[topic]
    pub question_id: u64,
    pub target: Address,
    pub token: Address,
    pub amount: i128,
}
/// Emitted by reopen_question() (#87).
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionReopened {
    #[topic]
    pub question_id: u64,
    pub payer: Address,
    pub amount: i128,
    pub created_at: u32,
    pub timeout_ledgers: u32,
}
/// #91: emitted by check_top_up_threshold() whenever a payer's Balance is
/// found at or below their own configured TopUpThreshold. Purely
/// informational — it never blocks or reverses anything; a backend watching
/// for it is the on-chain threshold mechanism this issue asked for, short of
/// a full delegated-pull design (see check_top_up_threshold()'s doc comment
/// for the scoping rationale).
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopUpNeeded {
    #[topic]
    pub payer: Address,
    pub balance: i128,
    pub threshold: i128,
}
/// Emitted by set_top_up_threshold() so a backend can see opt-in/opt-out
/// (threshold 0 = cleared) without polling storage.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopUpThresholdSet {
    #[topic]
    pub payer: Address,
    pub threshold: i128,
}
/// #92: emitted by lock_owed().
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwedLocked {
    #[topic]
    pub worker: Address,
    pub amount: i128,
    pub total_locked: i128,
}
/// #92: emitted by release_owed().
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwedReleased {
    #[topic]
    pub worker: Address,
    pub amount: i128,
    pub total_locked: i128,
}
/// #511: emitted by set_resolver() whenever the resolver address changes.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolverChanged {
    pub old_resolver: Option<Address>,
    pub new_resolver: Option<Address>,
}
/// #513: emitted by set_kyc_attestor() whenever the KYC attestor key changes.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KycAttestorChanged {
    pub old_attestor: Option<BytesN<32>>,
    pub new_attestor: BytesN<32>,
}
/// #514: emitted by set_quorum_bounds() whenever bounds change.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuorumBoundsChanged {
    pub old_min: u32,
    pub old_max: u32,
    pub new_min: u32,
    pub new_max: u32,
}
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimMinted {
    #[topic]
    pub question_id: u64,
    pub payer: Address,
    pub minted_at: u32,
}
/// Emitted when resolve_challengeable() opens a dispute window (#97).
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolutionChallengeable {
    #[topic]
    pub question_id: u64,
    pub dispute_deadline: u32,
}
/// Emitted when dispute_resolve() flags an in-flight resolution (#97).
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolutionDisputed {
    #[topic]
    pub question_id: u64,
}
/// Emitted by resolve_by_consensus() when one worker alone disagreed with an
/// otherwise unanimous quorum (#11). `established` says whether they were
/// past the threshold and therefore slashed (the slash itself is reported
/// by the usual WorkerSlashed event).
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnanimousDissent {
    #[topic]
    pub question_id: u64,
    pub worker: Address,
    pub established: bool,
}
/// Emitted when resolve_median() computes its median (#98).
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MedianComputed {
    #[topic]
    pub question_id: u64,
    pub median: i128,
    pub winners: u32,
}
/// Emitted by register_passkey() when a worker binds (or replaces) a
/// secp256r1 passkey public key to their Address.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PasskeyRegistered {
    #[topic]
    pub worker: Address,
}
/// Emitted by attest_kyc() when a subject's KYC attestation is recorded or
/// refreshed.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KycAttested {
    #[topic]
    pub subject: Address,
    pub expiry_ledger: u32,
}
/// Emitted by snapshot_stake() when a worker's stake is checkpointed at a
/// ledger.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StakeSnapshotted {
    #[topic]
    pub worker: Address,
    pub ledger: u32,
    pub stake: i128,
}
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReputationUpdated {
    #[topic]
    pub worker: Address,
    pub matched: u32,
    pub lost: u32,
}
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetPermissionChanged {
    #[topic]
    pub token: Address,
    pub allowed: bool,
}
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdminRotationProposed {
    #[topic]
    pub new_admin: Address,
    pub executable_at: u32,
}
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdminRotationCancelled {
    #[topic]
    pub new_admin: Address,
}
/// **Deprecated** — `AdminRotated` carries both addresses and supersedes
/// this event. `AdminRotationExecuted` is no longer emitted; it will be
/// removed in the next breaking release. Index `AdminRotated` instead.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdminRotationExecuted {
    #[topic]
    pub new_admin: Address,
}
/// #48: emitted by migrate_balances() for each (address, token) whose
/// Stake/Owed/Balance is moved to the target contract — one event per asset,
/// so a non-default-asset balance is reported with its own token instead of
/// being silently lumped into the default token's event. Allows an off-chain
/// orchestrator to confirm each address migrated and reconstruct a full audit
/// trail.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BalanceMigrated {
    #[topic]
    pub address: Address,
    #[topic]
    pub token: Address,
    pub stake: i128,
    pub owed: i128,
    pub balance: i128,
    pub target: Address,
}
/// Emitted on the target by import_balances() for each (address, token) it
/// credits, so an indexer watching the target sees balances arrive and can
/// match them to the source's BalanceMigrated event.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BalanceImported {
    #[topic]
    pub address: Address,
    #[topic]
    pub token: Address,
    pub stake: i128,
    pub owed: i128,
    pub balance: i128,
    pub source: Address,
}
/// #49: emitted when escalate() moves a question to the Disputed state.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionEscalated {
    #[topic]
    pub question_id: u64,
    pub first_workers: u32,
    pub first_losing_workers: u32,
}
/// #49: emitted when escalate_resolve() finalizes an escalated (Disputed)
/// question, either confirming or overturning the first quorum.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EscalationResolved {
    #[topic]
    pub question_id: u64,
    pub overturned: bool,
}
/// #50: emitted when a challenger posts a bond against an in-flight
/// PendingResolution via post_challenge_bond().
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChallengeBondPosted {
    #[topic]
    pub question_id: u64,
    pub challenger: Address,
    pub amount: i128,
}
/// #50: emitted when a challenger bond is returned (successful challenge) or
/// forfeited to the platform (spurious challenge) by finalize_resolve().
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChallengeBondSettled {
    #[topic]
    pub question_id: u64,
    pub challenger: Address,
    pub amount: i128,
    /// true = bond returned to challenger (challenge was valid/resolution was
    /// disputed), false = bond forfeited to platform (spurious challenge).
    pub returned: bool,
}
/// #128: emitted when the admin configures the public-goods routing.
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicGoodsConfigSet {
    pub address: Address,
    pub bps: u32,
}
/// Emitted when the migration source is set (`Some`) or cleared (`None`).
#[contractevent]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationSourceChanged {
    pub source: Option<Address>,
}
