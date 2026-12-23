# Error Codes

`ContractError` is a `#[repr(u32)]` enum. Its numeric discriminants are part of the
public ABI: clients match on the numbers, so a value is **frozen once published**
and must never be renumbered or reused. See
[`docs/versioning.md`](./versioning.md) for the change-class rules that govern
this file.

Allocation ranges:

| Range | Area |
| --- | --- |
| 1–19 | Core |
| 23–28 | Core (continued) |
| 30–38 | Core (continued) |
| 106 | Core (continued) |
| 200–201 | Quorum bounds |
| 300–311 | Features |
| 400–405 | Upgrades, pause and public-goods config |

Unlisted values are unassigned. New errors are appended inside the range that
matches their area; gaps are never back-filled.

## Lookup table

| Code | Variant | Meaning | Returned by | Suggested client action |
| --- | --- | --- | --- | --- |
| 1 | `AlreadyInitialized` | Contract has already been initialized. | `initialize` | Fix input — do not call `initialize` again. |
| 2 | `NotInitialized` | Contract has not been initialized yet. | `initialize`-gated entry points | Contact operator — wait for initialization. |
| 3 | `Unauthorized` | Caller is not permitted to perform this action. | Admin-gated entry points | Fix input — use the authorized account. |
| 4 | `InvalidAddress` | Address argument is invalid (e.g. zero address). | Entry points taking an `Address` | Fix input. |
| 5 | `InvalidAmount` | Amount argument is invalid (e.g. zero or negative). | Entry points taking an amount | Fix input. |
| 6 | `InvalidQuorum` | Quorum value is out of range. | Quorum configuration entry points | Fix input. |
| 7 | `InvalidThreshold` | Threshold value is out of range. | Threshold configuration entry points | Fix input. |
| 8 | `InvalidDeadline` | Deadline is in the past or otherwise invalid. | Deadline-taking entry points | Fix input. |
| 9 | `InvalidState` | Contract is in a state that does not allow this operation. | State-machine entry points | Retry after the state transition, or contact operator. |
| 10 | `InvalidInput` | Generic malformed input. | Entry points validating arguments | Fix input. |
| 11 | `NotFound` | Referenced record does not exist. | Lookup entry points | Fix input. |
| 12 | `AlreadyExists` | Record already exists. | Creation entry points | Fix input. |
| 13 | `Overflow` | Arithmetic overflow. | Arithmetic-heavy entry points | Fix input — reduce magnitudes. |
| 14 | `Underflow` | Arithmetic underflow. | Arithmetic-heavy entry points | Fix input — increase magnitudes. |
| 15 | `DivisionByZero` | Division by zero. | Arithmetic-heavy entry points | Fix input. |
| 16 | `InsufficientBalance` | Account balance is too low for the operation. | Transfer / funding entry points | Fix input — fund the account. |
| 17 | `InsufficientAllowance` | Allowance is too low for the operation. | Transfer entry points | Fix input — raise the allowance. |
| 18 | `Paused` | Contract (or the relevant feature) is paused. | Pausable entry points | Retry later, or contact operator. |
| 19 | `NotPaused` | Operation requires the contract to be paused. | Unpause-gated entry points | Fix input. |
| 23 | `InvalidConfig` | Configuration payload is invalid. | Config entry points | Fix input. |
| 24 | `ConfigLocked` | Configuration can no longer be changed. | Config entry points | Contact operator. |
| 25 | `InvalidVersion` | Version argument is invalid or unsupported. | Upgrade entry points | Fix input. |
| 26 | `UpgradeNotAllowed` | Upgrade is not permitted in the current state. | Upgrade entry points | Contact operator. |
| 27 | `InvalidHash` | Hash argument is invalid. | Hash-taking entry points | Fix input. |
| 28 | `InvalidSignature` | Signature verification failed. | Signature-verifying entry points | Fix input. |
| 30 | `InvalidNonce` | Nonce does not match the expected value. | Nonce-checked entry points | Retry with a fresh nonce. |
| 31 | `Expired` | Item has expired. | Expiry-checked entry points | Fix input — use a non-expired item. |
| 32 | `NotExpired` | Item has not expired yet. | Expiry-checked entry points | Retry later. |
| 33 | `InvalidStatus` | Status transition is not allowed. | Status-machine entry points | Fix input. |
| 34 | `InvalidRole` | Role is not recognized or not assignable. | Role-management entry points | Fix input. |
| 35 | `RoleAlreadyGranted` | Role is already held by the account. | Role-management entry points | Fix input — no-op. |
| 36 | `RoleNotGranted` | Account does not hold the required role. | Role-management entry points | Fix input. |
| 37 | `InvalidMember` | Member is not valid for this operation. | Membership entry points | Fix input. |
| 38 | `MemberAlreadyExists` | Member already exists. | Membership entry points | Fix input. |
| 106 | `InvalidPublicGoodsConfig` | Public-goods configuration is invalid. | Public-goods config entry points | Fix input. |
| 200 | `QuorumTooSmall` | Quorum is below the allowed minimum. | Quorum configuration entry points | Fix input. |
| 201 | `QuorumTooLarge` | Quorum is above the allowed maximum. | Quorum configuration entry points | Fix input. |
| 300 | `FeatureDisabled` | Feature is disabled. | Feature-gated entry points | Contact operator. |
| 301 | `FeatureAlreadyEnabled` | Feature is already enabled. | Feature-toggle entry points | Fix input — no-op. |
| 302 | `FeatureNotEnabled` | Feature is not enabled. | Feature-gated entry points | Fix input — enable the feature first. |
| 303 | `FeatureAlreadyDisabled` | Feature is already disabled. | Feature-toggle entry points | Fix input — no-op. |
| 304 | `InvalidFeature` | Feature identifier is not recognized. | Feature-toggle entry points | Fix input. |
| 305 | `FeatureLocked` | Feature cannot be toggled in the current state. | Feature-toggle entry points | Contact operator. |
| 306 | `FeatureDeprecated` | Feature has been deprecated. | Feature-gated entry points | Contact operator. |
| 307 | `FeatureNotSupported` | Feature is not supported by this deployment. | Feature-gated entry points | Contact operator. |
| 308 | `FeatureLimitReached` | Feature usage limit has been reached. | Feature-gated entry points | Retry later, or contact operator. |
| 309 | `FeatureNotConfigured` | Feature has no configuration set. | Feature-gated entry points | Contact operator. |
| 310 | `FeatureConfigInvalid` | Feature configuration is invalid. | Feature config entry points | Fix input. |
| 311 | `FeatureConfigLocked` | Feature configuration can no longer be changed. | Feature config entry points | Contact operator. |
| 400 | `UpgradeInProgress` | An upgrade is already in progress. | Upgrade entry points | Retry later. |
| 401 | `UpgradeNotReady` | Upgrade preconditions are not met. | Upgrade entry points | Retry later, or contact operator. |
| 402 | `InvalidUpgradeTarget` | Upgrade target is invalid. | Upgrade entry points | Fix input. |
| 403 | `PauseNotAllowed` | Pause is not permitted in the current state. | Pause entry points | Contact operator. |
| 404 | `UnpauseNotAllowed` | Unpause is not permitted in the current state. | Unpause entry points | Contact operator. |
| 405 | `InvalidPublicGoodsConfig` | Public-goods configuration is invalid. | Public-goods config entry points | Fix input. |

> **Note:** the exact variant names, discriminants and call sites above are
> authoritative only in `src/lib.rs`. If this table and the enum disagree, the
> enum wins — please open an issue so the table can be corrected.

## Retired and unused codes

These codes are **not** returned by the current contract. They must **never be
reused** for a new variant, and clients should treat them as unassigned.

| Code | Former variant | Status | Notes |
| --- | --- | --- | --- |
| 20 | — | Unassigned | Gap in the core range; never allocate. |
| 21 | — | Unassigned | Gap in the core range; never allocate. |
| 22 | — | Unassigned | Gap in the core range; never allocate. |
| 29 | — | Unassigned | Gap in the core range; never allocate. |
| 39–105 | — | Unassigned | Gap between core and public-goods config; never allocate. |
| 107–199 | — | Unassigned | Gap before quorum bounds; never allocate. |
| 202–299 | — | Unassigned | Gap before features; never allocate. |
| 312–399 | — | Unassigned | Gap before upgrades/pause; never allocate. |
| 406+ | — | Unassigned | Reserved for future upgrades/pause/public-goods config. |

Retired variants (removed from the enum) are listed here with their last known
code so that a client matching on the number can still recognize them:

| Code | Variant | Retired in | Notes |
| --- | --- | --- | --- |
| — | `AlreadyInitialized` (legacy) | — | Superseded by code `1`; the legacy discriminant must not be reused. |

## Related files

- `src/lib.rs` — the `ContractError` enum and its `#[repr(u32)]` discriminants.
- `src/test_error_codes.rs` — regression test asserting every discriminant
  matches this table (if present).
- [`docs/versioning.md`](./versioning.md) — change classes, including the
  code-breaking rules that forbid renumbering or reusing a discriminant.