//! Protocol constants for the OracleEscrow contract.
//!
//! Extracted from `src/lib.rs` so the economic parameters and resource caps
//! are reviewable in one place. All items are re-exported from `lib.rs` to
//! preserve existing visibility for tests and `sim/` callers.

/// 20% of the question amount is taken as the platform fee.
pub const PLATFORM_FEE_BPS: i128 = 2000;
/// 5% of a losing worker's slashable stake (active + unbonding, not the
/// question amount) is slashed to the platform per lost quorum. Capped at
/// whatever stake they actually have — slashing can never fail resolve() or
/// go negative — and ALSO capped per question, see SLASH_CAP_BPS_OF_AMOUNT.
pub const SLASH_BPS: i128 = 500;
/// Per-question cap on slashed stake, expressed in bps of the question amount.
pub const SLASH_CAP_BPS_OF_AMOUNT: i128 = 1000;
/// Portion of a slashed stake redistributed to the winning workers.
pub const SLASH_REDISTRIBUTE_BPS: i128 = 5000;
/// Denominator for all basis-point constants.
pub const BPS_DENOM: i128 = 10_000;
/// Minimum challenge bond, expressed in bps of the question amount.
pub const CHALLENGE_BOND_MIN_BPS: i128 = 500;

/// Number of ledgers in a day (5s per ledger).
pub const DAY_LEDGERS: u32 = 17_280;
/// Persistent storage TTL extension (30 days).
pub const PERSISTENT_TTL_EXTEND: u32 = 30 * DAY_LEDGERS;
/// Persistent storage TTL threshold (25 days).
pub const PERSISTENT_TTL_THRESHOLD: u32 = 25 * DAY_LEDGERS;
/// Instance storage TTL extension (30 days).
pub const INSTANCE_TTL_EXTEND: u32 = 30 * DAY_LEDGERS;
/// Instance storage TTL threshold (25 days).
pub const INSTANCE_TTL_THRESHOLD: u32 = 25 * DAY_LEDGERS;
/// Grace period after a refund becomes claimable.
pub const REFUND_GRACE_LEDGERS: u32 = 7 * DAY_LEDGERS;
/// Warmup period before a worker's stake becomes slashable.
pub const STAKE_WARMUP_LEDGERS: u32 = 7 * DAY_LEDGERS;
/// Minimum unbonding period for worker stake.
pub const MIN_UNBONDING_LEDGERS: u32 = 7 * DAY_LEDGERS;

/// Maximum number of pending items returned per page.
pub const MAX_PENDING_PAGE: u32 = 100;
/// Maximum number of allowed assets per question.
pub const MAX_ALLOWED_ASSETS: u32 = 10;
/// Maximum number of assets in a basket.
pub const MAX_BASKET_ASSETS: u32 = 10;
/// Maximum timeout for a question, in ledgers.
pub const MAX_TIMEOUT_LEDGERS: u32 = 30 * DAY_LEDGERS;
/// Maximum dispute window, in ledgers.
pub const MAX_DISPUTE_WINDOW_LEDGERS: u32 = 30 * DAY_LEDGERS;

/// Largest `workers.len() + losing_workers.len()` resolve() accepts. Derived
/// from measured WASM resource use re-priced against live mainnet limits,
/// see docs/RESOURCE_LIMITS.md; test_resources.rs fails CI if resolve() at
/// this size stops fitting inside the safety margin.
#[cfg(not(feature = "bench-uncapped-quorum"))]
pub const MAX_QUORUM_SIZE: u32 = 20;
/// Uncapped quorum size used by the benchmark feature build.
#[cfg(feature = "bench-uncapped-quorum")]
pub const MAX_QUORUM_SIZE: u32 = 100;

/// Maximum number of entries kept on the leaderboard.
pub const LEADERBOARD_CAP: u32 = 100;
/// Default number of established answers required before resolution.
pub const DEFAULT_ESTABLISHED_ANSWER_COUNT: u32 = 3;

/// Delay before an upgrade can be applied, in ledgers.
pub const UPGRADE_DELAY_LEDGERS: u32 = 7 * DAY_LEDGERS;
/// Delay before an admin rotation can be applied, in ledgers.
pub const ADMIN_ROTATION_DELAY_LEDGERS: u32 = 7 * DAY_LEDGERS;

/// Contract version reported by the interface.
#[cfg(not(feature = "upgrade-test-v3"))]
pub const CONTRACT_VERSION: u32 = 1;
/// Contract version used by the upgrade-test-v3 feature build.
#[cfg(feature = "upgrade-test-v3")]
pub const CONTRACT_VERSION: u32 = 3;

// Compile-time invariants tying the economic parameters together.
const _: () = assert!(PLATFORM_FEE_BPS + SLASH_BPS <= BPS_DENOM);
const _: () = assert!(SLASH_REDISTRIBUTE_BPS <= BPS_DENOM);
