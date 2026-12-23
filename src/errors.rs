//! Contract error codes.
//!
//! Error codes are part of the public ABI: a value is frozen once published
//! and must never be renumbered or reused. Allocation: 1-19, 23-28, 30-38 and
//! 106 for core errors, 200-201 for quorum bounds, 300-311 for features, and
//! 400-405 for upgrades, pause and public-goods config. Unlisted values are
//! unassigned.

use soroban_sdk::contracterror;

#[contracterror]
#[repr(u32)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub enum ContractError {
    /// The contract has already been initialized.
    AlreadyInitialized = 1,
    /// The contract has not been initialized.
    NotInitialized = 2,
    /// The caller is not authorized to perform this action.
    Unauthorized = 3,
    /// The escrow was not found.
    EscrowNotFound = 4,
    /// The escrow is not in a state that allows this action.
    InvalidState = 5,
    /// The provided amount is invalid.
    InvalidAmount = 6,
    /// The provided deadline is invalid.
    InvalidDeadline = 7,
    /// The provided milestone is invalid.
    InvalidMilestone = 8,
    /// The provided oracle is invalid.
    InvalidOracle = 9,
    /// The provided token is invalid.
    InvalidToken = 10,
    /// The provided recipient is invalid.
    InvalidRecipient = 11,
    /// The provided arbiter is invalid.
    InvalidArbiter = 12,
    /// The provided fee is invalid.
    InvalidFee = 13,
    /// The provided quorum is invalid.
    InvalidQuorum = 14,
    /// The quorum is too large.
    QuorumTooLarge = 15,
    /// The escrow has already been funded.
    AlreadyFunded = 16,
    /// The escrow has not been funded.
    NotFunded = 17,
    /// The escrow has already been released.
    AlreadyReleased = 18,
    /// The escrow has already been refunded.
    AlreadyRefunded = 19,
    /// The escrow has already been disputed.
    AlreadyDisputed = 23,
    /// The escrow is not disputed.
    NotDisputed = 24,
    /// The dispute has already been resolved.
    DisputeAlreadyResolved = 25,
    /// The dispute has not been resolved.
    DisputeNotResolved = 26,
    /// The provided evidence is invalid.
    InvalidEvidence = 27,
    /// The provided resolution is invalid.
    InvalidResolution = 28,
    /// The escrow has expired.
    EscrowExpired = 30,
    /// The escrow has not expired.
    EscrowNotExpired = 31,
    /// The milestone has already been approved.
    MilestoneAlreadyApproved = 32,
    /// The milestone has not been approved.
    MilestoneNotApproved = 33,
    /// The milestone has already been rejected.
    MilestoneAlreadyRejected = 34,
    /// The milestone has not been rejected.
    MilestoneNotRejected = 35,
    /// The milestone has already been paid.
    MilestoneAlreadyPaid = 36,
    /// The milestone has not been paid.
    MilestoneNotPaid = 37,
    /// The milestone is out of order.
    MilestoneOutOfOrder = 38,
    /// The contract is paused.
    ContractPaused = 106,
    /// The quorum is below the minimum bound.
    QuorumTooSmall = 200,
    /// The quorum exceeds the maximum bound.
    QuorumExceedsBound = 201,
    /// The feature is not enabled.
    FeatureNotEnabled = 300,
    /// The feature is already enabled.
    FeatureAlreadyEnabled = 301,
    /// The feature is not supported.
    FeatureNotSupported = 302,
    /// The feature configuration is invalid.
    InvalidFeatureConfig = 303,
    /// The feature is deprecated.
    FeatureDeprecated = 304,
    /// The feature is disabled.
    FeatureDisabled = 305,
    /// The feature is already disabled.
    FeatureAlreadyDisabled = 306,
    /// The feature limit has been reached.
    FeatureLimitReached = 307,
    /// The feature is locked.
    FeatureLocked = 308,
    /// The feature is not locked.
    FeatureNotLocked = 309,
    /// The feature version is unsupported.
    UnsupportedFeatureVersion = 310,
    /// The feature migration is required.
    FeatureMigrationRequired = 311,
    /// The upgrade is not authorized.
    UpgradeUnauthorized = 400,
    /// The upgrade deadline has passed.
    UpgradeDeadlinePassed = 401,
    /// The upgrade is already in progress.
    UpgradeInProgress = 402,
    /// The upgrade is not in progress.
    UpgradeNotInProgress = 403,
    /// The pause configuration is invalid.
    InvalidPauseConfig = 404,
    /// The public-goods configuration is invalid.
    InvalidPublicGoodsConfig = 405,
}
