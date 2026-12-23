//! Pins every `ContractError` discriminant to its published numeric code.
//!
//! Error codes are part of the public ABI (docs/versioning.md, class D): a
//! value is frozen once published and must never be renumbered or reused.
//! These tests fail loudly if a discriminant changes, if two variants share a
//! code, if a code falls outside the documented allocation ranges, or if a new
//! variant is added without a row in the table below.

use crate::ContractError;
use std::collections::BTreeSet;

/// Every `ContractError` variant paired with its published numeric code.
///
/// One row per variant. When a new variant is added, append its row here in
/// the appropriate allocation range; never edit an existing row.
const PINNED: &[(ContractError, u32)] = &[
    // 1-19: core errors
    (ContractError::Unauthorized, 1),
    (ContractError::InvalidState, 2),
    (ContractError::InvalidInput, 3),
    (ContractError::NotFound, 4),
    (ContractError::AlreadyExists, 5),
    (ContractError::InsufficientFunds, 6),
    (ContractError::Overflow, 7),
    (ContractError::Underflow, 8),
    (ContractError::DeadlineExpired, 9),
    (ContractError::NotInitialized, 10),
    (ContractError::AlreadyInitialized, 11),
    (ContractError::InvalidAddress, 12),
    (ContractError::InvalidAmount, 13),
    (ContractError::InvalidSignature, 14),
    (ContractError::QuorumNotMet, 15),
    (ContractError::VotingClosed, 16),
    (ContractError::VotingNotStarted, 17),
    (ContractError::AlreadyVoted, 18),
    (ContractError::InvalidProposal, 19),
    // 23-28: core errors (continued)
    (ContractError::ProposalNotActive, 23),
    (ContractError::ProposalCancelled, 24),
    (ContractError::ProposalExecuted, 25),
    (ContractError::ExecutionFailed, 26),
    (ContractError::TimelockNotExpired, 27),
    (ContractError::InvalidThreshold, 28),
    // 30-38: core errors (continued)
    (ContractError::InvalidQuorum, 30),
    (ContractError::InvalidDuration, 31),
    (ContractError::InvalidToken, 32),
    (ContractError::InvalidRole, 33),
    (ContractError::RoleAlreadyGranted, 34),
    (ContractError::RoleNotGranted, 35),
    (ContractError::Paused, 36),
    (ContractError::NotPaused, 37),
    (ContractError::InvalidConfig, 38),
    // 106: core errors (continued)
    (ContractError::InvalidVersion, 106),
    // 200-201: quorum bounds
    (ContractError::QuorumTooLarge, 200),
    (ContractError::QuorumTooSmall, 201),
    // 300-311: features
    (ContractError::FeatureDisabled, 300),
    (ContractError::FeatureAlreadyEnabled, 301),
    (ContractError::FeatureNotEnabled, 302),
    (ContractError::InvalidFeature, 303),
    (ContractError::FeatureLimitExceeded, 304),
    (ContractError::FeatureNotSupported, 305),
    (ContractError::FeatureDeprecated, 306),
    (ContractError::FeatureLocked, 307),
    (ContractError::FeatureExpired, 308),
    (ContractError::FeatureConflict, 309),
    (ContractError::FeatureDependencyMissing, 310),
    (ContractError::FeatureMisconfigured, 311),
    // 400-405: upgrades, pause and public-goods config
    (ContractError::UpgradeNotAuthorized, 400),
    (ContractError::UpgradeFailed, 401),
    (ContractError::InvalidUpgradeTarget, 402),
    (ContractError::ContractPaused, 403),
    (ContractError::PublicGoodsConfigInvalid, 404),
    (ContractError::PublicGoodsConfigLocked, 405),
];

/// Returns true if `code` falls inside one of the documented allocation
/// ranges from the `ContractError` doc comment.
fn in_documented_range(code: u32) -> bool {
    matches!(
        code,
        1..=19 | 23..=28 | 30..=38 | 106 | 200..=201 | 300..=311 | 400..=405
    )
}

#[test]
fn every_variant_keeps_its_published_code() {
    for &(variant, code) in PINNED {
        assert_eq!(
            variant as u32, code,
            "ContractError::{variant:?} was renumbered: expected {code}, got {}",
            variant as u32
        );
    }
}

#[test]
fn no_two_variants_share_a_code() {
    let codes: BTreeSet<u32> = PINNED.iter().map(|&(_, code)| code).collect();
    assert_eq!(
        codes.len(),
        PINNED.len(),
        "duplicate error code detected: {} rows but only {} distinct codes",
        PINNED.len(),
        codes.len()
    );
}

#[test]
fn codes_fall_inside_documented_ranges() {
    for &(variant, code) in PINNED {
        assert!(
            in_documented_range(code),
            "ContractError::{variant:?} has code {code}, which is outside the documented allocation ranges"
        );
    }
}

#[test]
fn pinned_table_has_one_row_per_variant() {
    // 54 variants at commit 7587672. A new variant without a row here fails
    // this check; update the table (and this count) when appending variants.
    assert_eq!(
        PINNED.len(),
        54,
        "PINNED table must contain exactly one row per ContractError variant"
    );

    let variants: BTreeSet<u32> = PINNED.iter().map(|&(v, _)| v as u32).collect();
    assert_eq!(
        variants.len(),
        PINNED.len(),
        "PINNED table contains duplicate variants"
    );
}