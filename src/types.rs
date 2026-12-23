use soroban_sdk::{contracttype, Address, BytesN, Symbol, Vec};

#[contracttype]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Pending,
    Resolved,
    Refunded,
    /// Moved to another contract instance by migrate_pending(). Terminal,
    /// like Resolved/Refunded — the funds and the obligation now live in
    /// the target contract, under the same question_id.
    Migrated,
    /// #97 dispute-window finality: set by resolve_challengeable() instead
    /// of Resolved. Nothing has been credited or slashed yet — the actual
    /// worker lists and payout are held in DataKey::PendingResolution until
    /// finalize_resolve() (after the dispute window, if undisputed) moves
    /// the question to Resolved. Distinct from Pending: refund()/
    /// refund_timeout() no longer apply once a resolution is in flight.
    ResolvedPending,
    /// #49 second-tier dispute quorum: entered by escalate() as an
    /// intermediate step between Pending and Resolved/Refunded. The first
    /// quorum's verdict is recorded in DataKey::EscalatedQuestion; a second
    /// quorum must still confirm (or override) before the question settles.
    /// refund() / refund_timeout() no longer apply once a question is
    /// Disputed — the admin must call escalate_resolve() or
    /// admin_refund_disputed() to finalize.
    Disputed,
}
#[contracttype]
#[derive(Clone, Debug)]
pub struct Question {
    pub payer: Address,
    /// Native units of `token`. Zero for a basket question (#30).
    pub amount: i128,
    pub status: Status,
    pub created_at: u32,
    /// Snapshotted from the global TimeoutLedgers default at submit() time —
    /// deliberately NOT re-read from the global value at refund_timeout()
    /// time. If it were, a malicious or compromised admin could call
    /// set_timeout_ledgers() to retroactively push out the deadline on an
    /// already-pending question, defeating the entire point of the
    /// permissionless escape hatch. set_timeout_ledgers() only affects
    /// questions submitted AFTER the change. migrate_pending() carries both
    /// created_at and timeout_ledgers across unchanged for the same reason.
    pub timeout_ledgers: u32,
    /// The asset this question was opened in. For a basket question (#30)
    /// this is the first leg's asset and is only a placeholder; the payout
    /// is AssetKey::QuestionBasket, read via get_question_basket().
    pub token: Address,
}
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingAdminRotation {
    pub new_admin: Address,
    pub executable_at: u32,
}
/// One top-up that has not finished warming up. Each tranche keeps its own
/// clock so a later top-up never delays the maturity of an earlier one (#194).
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WarmingTranche {
    pub amount: i128,
    /// Ledger the top-up was made; matures at since + STAKE_WARMUP_LEDGERS.
    pub since: u32,
}
/// A worker's bond. `settled + warming` is the active stake get_stake()
/// reports; `unbonding` has left the active stake but is still slashable
/// until `unbonding_release_at`.
#[contracttype]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StakeInfo {
    /// Stake that has been bonded for at least STAKE_WARMUP_LEDGERS.
    pub settled: i128,
    /// Sum of `warming_tranches` amounts.
    pub warming: i128,
    /// Top-ups not yet matured, oldest first. None when nothing is warming.
    pub warming_tranches: Option<Vec<WarmingTranche>>,
    /// Requested for withdrawal via begin_unstake(), claimable via
    /// complete_unstake() once `unbonding_release_at` is reached.
    pub unbonding: i128,
    pub unbonding_release_at: u32,
}
#[contracttype]
pub enum DataKey {
    Admin,
    Token,
    Platform,
    /// Number of ledgers a question may sit Pending before ANYONE (not just
    /// the admin) can trigger a full refund. This is the fail-safe: v1's
    /// single-admin settlement authority is a liveness risk if the backend
    /// goes down or misbehaves, so the contract itself guarantees payers
    /// are never permanently stuck waiting on it.
    TimeoutLedgers,
    Question(u64),
    /// Worker's posted default-asset bond (a StakeInfo). Staking is opt-in —
    /// a worker who never stakes is never slashed, they just don't carry the
    /// credibility a stake signals. This contract never reads Stake to gate
    /// participation (that would mean an on-chain read on every dispatch
    /// decision, which doesn't scale) — the backend does that off-chain
    /// instead, via a periodically-refreshed cache of get_matured_stake().
    /// Unbonding (begin_unstake/complete_unstake) is what makes that cache
    /// safe: a worker can no longer unstake to zero between answering and
    /// resolve() and escape the slash.
    Stake(Address),
    /// Worker's accrued-but-unwithdrawn default-asset earnings from
    /// resolve() calls. resolve() credits this instead of transferring funds
    /// individually, so a worker who answers many questions pays one
    /// network fee (via withdraw()) instead of receiving N separate
    /// incoming transfers.
    Owed(Address),
    /// Payer's default-asset prepaid balance, mirror image of Owed: deposit()
    /// locks funds in once (one signature, one network fee), then charge() — admin-only,
    /// no payer signature per call — draws down against it to open questions
    /// exactly as submit() does. Lets a metered integrator pay like an API
    /// key + invoice instead of signing a transaction per question.
    Balance(Address),
    /// Pending-question index: a dense array PendingAt(0..PendingCount) of
    /// question ids plus the reverse map PendingPos(id), maintained with
    /// swap-remove so add/remove are O(1). This is what makes "enumerate
    /// every Pending question" a contract read instead of an event-replay
    /// problem (events only live ~7 days on RPC). Order is NOT stable
    /// across removals — see list_pending().
    PendingCount,
    PendingAt(u32),
    PendingPos(u64),
    /// Set by THIS contract's admin on a migration TARGET: the one source
    /// contract allowed to call import_question() here.
    MigrationSource,
    /// Admin-settable lower bound on `workers.len() + losing_workers.len()`
    /// for resolve() (issue #85). Absent means unbounded (today's
    /// behavior) — see `set_quorum_bounds()` / `get_quorum_bounds()`.
    MinQuorum,
    /// Admin-settable upper bound, same shape as `MinQuorum`. Independent
    /// of the fixed `MAX_QUORUM_SIZE` resource-safety cap, which always
    /// applies regardless of this being configured.
    MaxQuorum,
    /// Issue #83: total number of resolve() calls a worker has been in the
    /// credited `workers` list for. Maintained alongside (not instead of)
    /// `LeaderboardEntries` so a worker's full count survives even after
    /// falling out of the bounded top-N.
    ResolvedCount(Address),
    /// Issue #83: bounded `Vec<(Address, u32)>`, capped at LEADERBOARD_CAP,
    /// sorted descending by resolved count. Persistent storage (TTL extended
    /// on write) so it isn't bloating every instance-storage invocation.
    LeaderboardEntries,
    /// #91: payer-set floor on their own Balance(Address). Checked only by
    /// the new permissionless check_top_up_threshold() — see that fn's docs
    /// for why charge() itself is left untouched.
    TopUpThreshold(Address),
    /// #92: amount of a worker's Owed(Address) currently pledged as
    /// collateral and therefore excluded from what do_withdraw() will pay
    /// out. Set only via lock_owed()/release_owed(), gated to whichever
    /// single address set_lending_authority() has registered.
    OwedLock(Address),
    /// #92: the one address (e.g. a lending protocol contract) authorized to
    /// call lock_owed()/release_owed(). Admin-registered, mirroring the
    /// MigrationSource single-authority pattern above.
    LendingAuthority,
    /// #93: non-transferable proof-of-verified-claim record for a resolved
    /// question, keyed by question_id. Minted opt-in via mint_claim() — see
    /// that fn's docs for why resolve() itself doesn't mint automatically.
    Claim(u64),
    /// #94: a worker's on-chain win/loss tally. Updated opt-in via
    /// record_reputation() — see that fn's docs for why resolve() itself
    /// isn't touched.
    Reputation(Address),
    /// #94: guards record_reputation() against being called twice for the
    /// same question_id, which would double-count that resolution.
    ReputationRecorded(u64),
    /// #97 dispute-window finality: the not-yet-credited resolution recorded
    /// by resolve_challengeable(), keyed by question_id. Holds the worker
    /// lists, the dispute deadline and whether it's been disputed.
    PendingResolution(u64),
    /// A worker's registered secp256r1 public key (SEC-1-encoded, 65
    /// bytes), used by verify_passkey_auth() as a simplified stand-in for a
    /// full WebAuthn/passkey ceremony — see the doc comment on
    /// register_passkey() for what this deliberately does not model.
    PasskeyPubkey(Address),
    /// Ed25519 public key of the trusted KYC attestor, set by the admin via
    /// set_kyc_attestor(). Absent means no attestor is configured and
    /// attest_kyc() always fails — see docs/kyc-attestation.md for why this
    /// contract never itself gates on the resulting attestation.
    KycAttestorPubkey,
    /// Ledger sequence until which `Address` is considered KYC-attested,
    /// written by attest_kyc().
    KycAttestation(Address),
    /// A worker's stake (as get_stake() would have reported it at the time)
    /// captured at a specific ledger sequence by snapshot_stake(). See
    /// docs/stake-snapshot.md for why this is an explicit, caller-paid
    /// checkpoint rather than continuous on-chain history.
    StakeSnapshot(Address, u32),
    /// Optional commitment for a question; absent on questions created before
    /// schema commitments were introduced.
    QuestionSchemaHash(u64),
    /// Number of questions opened with this caller-defined category. Callers
    /// should use a bounded vocabulary to avoid unbounded key growth.
    CategoryCount(Symbol),
    /// #48 atomic balance migration: a dense Vec<Address> of every address
    /// that has ever had a non-zero Stake, Owed, or Balance entry written by
    /// this contract. Append-only: addresses are never removed, so entries
    /// may be zero-balance after migrate_balances(). Insert is O(1) via a
    /// parallel position map ParticipantPos(Address). Provides the
    /// enumeration primitive that migrate_balances() needs — see that
    /// function's doc comment for why this approach was chosen over
    /// off-chain indexing.
    /// The value stored is a u32 count (the total number of tracked addresses).
    ParticipantList,
    /// #48: forward index — Address stored at position `u32` in the
    /// participant list. Separate from PendingAt to avoid any index collision.
    ParticipantAt(u32),
    /// #48: reverse map so ParticipantList membership can be checked in O(1).
    /// Value is the u32 position of this address in the list.
    ParticipantPos(Address),
    /// #49 second-tier quorum: the first-quorum verdict recorded by
    /// escalate() for `question_id`. Holds the winning and losing worker
    /// lists so the second quorum can confirm or override them.
    EscalatedQuestion(u64),
    /// #50 bonded challenger: the bond posted by a challenger for
    /// `question_id` via post_challenge_bond(). Held in escrow here until
    /// finalize_resolve() either returns it (challenge was valid — the
    /// resolution was disputed and overturned or sent to second tier) or
    /// forfeits it to the platform (challenge was spurious — the window
    /// elapsed with no dispute flag, or the challenge was overruled).
    ChallengerBond(u64),
    /// #105 delegated resolver: an optional Address that is allowed to call
    /// resolve() in place of the admin. Absent (storage key not present)
    /// means no resolver has been set and only the admin may call resolve().
    /// Stored in instance storage alongside Admin so a single bump_instance()
    /// extends both. Set (and cleared) exclusively via set_resolver(), which
    /// is admin-gated. Does NOT grant access to refund(), charge(),
    /// set_admin(), set_timeout_ledgers(), or any other admin-only function.
    Resolver,
    /// #11: admin-configured threshold (see set_established_answer_count())
    /// used by resolve_by_consensus() to decide when a lone dissenter from
    /// an otherwise-unanimous quorum should be slashed.
    EstablishedAnswerCount,
    /// #47: the proposed in-place code upgrade awaiting its delay (see
    /// propose_upgrade()/execute_upgrade()). Absent means none is pending.
    PendingUpgrade,
    /// #109: circuit-breaker flag toggled by set_paused(). Absent means not
    /// paused (the default, preserving today's behavior).
    Paused,
    /// #110 health counters, maintained alongside the state transitions
    /// get_health() reports on. All saturate rather than trap (see
    /// bump_counter()/drop_counter()) since they are observability only.
    OpenQuestionCount,
    TotalOpenedCount,
    TotalResolvedCount,
    TotalRefundedCount,
    TotalMigratedCount,
    /// #128: public-goods fee-routing target (see set_public_goods_config()).
    PublicGoodsAddress,
    /// #128: public-goods fee-routing share in bps, paired with
    /// PublicGoodsAddress. Absent/0 means no routing (today's behavior).
    PublicGoodsBps,
    /// #125: pending worker answer hash, keyed by question and worker.
    Commit(u64, Address),
}
#[contracttype]
pub enum AssetKey {
    QuestionToken(u64),
    /// #30: per-asset legs `(token, amount)` of a basket question. Present
    /// only for questions opened with submit_basket().
    QuestionBasket(u64),
    AllowedToken(Address),
    TokenDecimals(Address),
    OwedAsset(Address, Address),
    BalanceAsset(Address, Address),
    StakeAsset(Address, Address),
    AllowedAssetCount,
    PendingAdminRotation,
}
/// #47: an in-place code upgrade scheduled via propose_upgrade(), stored
/// under DataKey::PendingUpgrade until cancelled or executed.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingUpgrade {
    pub wasm_hash: BytesN<32>,
    pub executable_at: u32,
}
/// #110 health counters, maintained alongside the state transitions
/// get_health() reports on. All saturate rather than trap (see
/// bump_counter()/drop_counter()) since they are observability only.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractHealth {
    /// Questions currently Pending.
    pub open_question_count: u32,
    /// Cumulative questions that have ever entered Pending.
    pub total_opened: u32,
    /// Cumulative questions settled as Resolved.
    pub total_resolved: u32,
    /// Cumulative questions settled as Refunded (admin + timeout).
    pub total_refunded: u32,
    /// Cumulative questions closed via migrate_pending() (Migrated exit).
    pub total_migrated: u32,
    /// The contract's own balance of the default token: escrowed questions
    /// + prepaid balances + stakes + owed-but-unwithdrawn earnings. This is
    /// TVL in the default asset only; other allowlisted assets are readable
    /// via their own token contract's balance().
    pub token_balance: i128,
    pub admin: Address,
    pub token: Address,
    pub platform: Address,
    /// #109 circuit-breaker state.
    pub paused: bool,
}
/// Issue #84: the would-be outcome of calling resolve() with the given
/// question_id/workers/losing_workers, computed WITHOUT mutating any
/// storage or transferring/crediting anything. Mirrors resolve()'s
/// fee/pool/share/dust/slash arithmetic exactly (same constants, same
/// integer division), so a caller can check the exact split beforehand
/// instead of hand-replicating it off-chain.
#[contracttype]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvePreview {
    /// Platform fee taken off the top (PLATFORM_FEE_BPS of the question's
    /// amount).
    pub fee: i128,
    /// Integer-division remainder from splitting `pool` evenly across
    /// `workers`, which resolve() folds into the platform's take.
    pub dust: i128,
    /// What EACH matching worker in `workers` would be credited:
    /// their base pool share plus their equal cut of the redistributed
    /// slash (SLASH_REDISTRIBUTE_BPS fraction of total_slashed / n).
    pub share_per_worker: i128,
    /// Sum of what would be slashed from all `losing_workers` combined
    /// (each capped individually the same way `slash()` caps it; a
    /// worker with no stake contributes 0, same as the real resolve()).
    pub total_slashed: i128,
    /// What the platform address would end up with: fee + dust +
    /// platform half of total_slashed + any redistribution remainder dust,
    /// minus the public-goods share below.
    pub platform_take: i128,
    /// Share of the gross platform take routed to the public-goods address
    /// configured by `set_public_goods_config()`; 0 when routing is inactive.
    pub public_goods_take: i128,
}
/// #93: a non-transferable proof that `question_id` was adjudicated. There
/// is deliberately no transfer/approve function anywhere in this contract
/// for this record, which is what makes it non-transferable — see
/// mint_claim()'s doc comment for the rest of this issue's scoping.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimRecord {
    pub question_id: u64,
    pub payer: Address,
    /// Ledger sequence resolve() actually settled the question at, NOT
    /// necessarily when mint_claim() was called — see mint_claim()'s docs
    /// for why these currently coincide in this scoped-down version.
    pub resolved_at: u32,
    pub minted_at: u32,
}
/// #94: a worker's cumulative on-chain win/loss tally. "Soulbound" here
/// means: no function in this contract ever moves one address's Reputation
/// entry to another address, and there is no owner-settable transfer path —
/// the record is bound to the Address key it lives under for the life of
/// the contract. See record_reputation()'s doc comment for scoping.
#[contracttype]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReputationInfo {
    pub matched: u32,
    pub lost: u32,
}
/// #97: the not-yet-credited resolution recorded by resolve_challengeable(),
/// awaiting either a dispute_resolve() flag or finalize_resolve() after the
/// window elapses.
#[contracttype]
#[derive(Clone, Debug)]
pub struct PendingResolution {
    pub workers: Vec<Address>,
    pub losing_workers: Vec<Address>,
    pub dispute_deadline: u32,
    pub disputed: bool,
}
/// #49: the first-quorum verdict recorded by escalate(), stored under
/// DataKey::EscalatedQuestion(question_id). The second quorum (via
/// escalate_resolve()) can confirm or supply its own worker lists, which
/// override the first quorum's if they differ.
#[contracttype]
#[derive(Clone, Debug)]
pub struct EscalatedQuestion {
    /// Workers the first quorum agreed matched the correct answer.
    pub first_workers: Vec<Address>,
    /// Workers the first quorum agreed were wrong.
    pub first_losing_workers: Vec<Address>,
}
/// #50: a challenger's posted bond against an in-flight PendingResolution.
/// Stored under DataKey::ChallengerBond(question_id).
#[contracttype]
#[derive(Clone, Debug)]
pub struct ChallengerBondEntry {
    pub challenger: Address,
    pub amount: i128,
}
/// #98: one worker's numeric answer, as passed to resolve_median(). A
/// struct (rather than a bare tuple) so it derives #[contracttype] cleanly.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnswerEntry {
    pub worker: Address,
    pub value: i128,
}
/// #11: one worker's answer, as passed to resolve_by_consensus(). `answer`
/// is a commitment (e.g. sha256 of the normalized answer) — the contract
/// only ever compares these for equality.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsensusAnswer {
    pub worker: Address,
    pub answer: BytesN<32>,
}
