# Storage Layout

This document catalogs every storage key used by the Arbiter contract: its value type, the storage class it lives in (instance, persistent, or temporary), which functions write, read, and remove it, and its TTL policy.

It complements — and does not replace — two other sources of truth:

- [`docs/ttl-archival.md`](./ttl-archival.md) — the authoritative description of TTL extension and archival behavior. This document only summarizes the TTL policy per key and links there for details.
- `src/test_upgrade.rs::storage_layout_is_pinned` — the golden-XDR test that pins the serialized layout of the key enums and value types. If you change a key's shape or add a variant, that test must be updated alongside this document.

## Key enums

Storage keys are split across two `#[contracttype]` enums in `src/lib.rs`:

- **`DataKey`** — contract-wide, singleton keys (admin, token, platform, counters, etc.).
- **`AssetKey`** — per-asset keys, keyed by question id and/or token address.

Both enums are serialized as XDR `ScVal` and used as the `ScVal` key in `env.storage().<class>().<op>(&key)`. The storage class is **not** encoded in the key type; it is chosen per call site. The tables below record the class actually used in the code.

## `DataKey` variants

| Key variant | Value type | Storage class | Written by | Read by | Removed by | TTL policy |
| --- | --- | --- | --- | --- | --- | --- |
| `Admin` | `Address` | instance | `initialize` | `admin`, `require_admin`, `set_admin` (auth checks) | — (never removed) | Instance storage; extended with the contract instance. See [ttl-archival.md](./ttl-archival.md). |
| `Token` | `Address` | instance | `initialize` | `token`, payout/refund paths | — (never removed) | Instance storage; extended with the contract instance. |
| `Platform` | `Address` | instance | `initialize`, `set_platform` | `platform`, fee routing | — (never removed) | Instance storage; extended with the contract instance. |
| `QuestionCount` | `u64` | instance | `submit_question`, `submit_basket` (increment) | `submit_question`, `submit_basket`, `question_count` | — (monotonic counter) | Instance storage; extended with the contract instance. |
| `Question(u64)` | `Question` | persistent | `submit_question`, `submit_basket`, `resolve`, `claim` (status/state updates) | `get_question`, `resolve`, `claim`, `refund`, view helpers | — (retained for audit/history) | Persistent; TTL extended on write/read per [ttl-archival.md](./ttl-archival.md). |
| `OwedAsset(Address)` | `i128` | persistent | `claim`, `refund`, fee/royalty accrual paths | `claim`, `withdraw_owed`, balance views | `withdraw_owed` (zeroes/removes on full withdrawal) | Persistent; TTL extended on write/read per [ttl-archival.md](./ttl-archival.md). |
| `Commit(u64, Address)` | `i128` | persistent | — (see note on dead variants) | — | — | Reserved for #125; not currently written. |
| `Paused` | `bool` | instance | `set_paused` | `require_not_paused`, `is_paused` | `set_paused(false)` (or removal) | Instance storage; extended with the contract instance. |
| `FeeBps` | `u32` | instance | `initialize`, `set_fee_bps` | fee calculation paths | — (never removed) | Instance storage; extended with the contract instance. |

> **Note:** The exact set of `DataKey` variants is defined in `src/lib.rs` (see the `DataKey` enum). Every variant present there must have a row above. If a variant is added, add a row and update `storage_layout_is_pinned`.

## `AssetKey` variants

| Key variant | Value type | Storage class | Written by | Read by | Removed by | TTL policy |
| --- | --- | --- | --- | --- | --- | --- |
| `QuestionToken(u64)` | `Address` | persistent | `submit_question` (single-token questions) | `resolve`, `claim`, `refund`, token lookups | — (retained) | Persistent; TTL extended on write/read per [ttl-archival.md](./ttl-archival.md). |
| `QuestionLegs(u64)` | `Vec<(Address, i128)>` | persistent | `submit_basket` (per-asset legs of a basket question) | `resolve`, `claim`, `refund`, basket payout paths | — (retained) | Persistent; TTL extended on write/read per [ttl-archival.md](./ttl-archival.md). |
| `QuestionBalance(u64, Address)` | `i128` | persistent | `claim`, `refund`, position updates | `claim`, `refund`, balance views | `claim`/`refund` on full settlement (zeroes/removes) | Persistent; TTL extended on write/read per [ttl-archival.md](./ttl-archival.md). |
| `QuestionResolved(u64)` | `bool` | persistent | `resolve` | `claim`, `refund`, `resolve` (idempotency guard) | — (retained) | Persistent; TTL extended on write/read per [ttl-archival.md](./ttl-archival.md). |

> **Note:** The exact set of `AssetKey` variants is defined in `src/lib.rs` (see the `AssetKey` enum). Every variant present there must have a row above. If a variant is added, add a row and update `storage_layout_is_pinned`.

## Instance-storage size growth

Instance storage is loaded and written as a single ledger entry and is subject to the ledger's entry-size limits. **Anything that scales with the number of users, questions, or assets must not live in instance storage.** Concretely:

- Per-question data (`Question(u64)`, `QuestionToken`, `QuestionLegs`, `QuestionResolved`) is **persistent**, not instance.
- Per-user balances and owed amounts (`OwedAsset(Address)`, `QuestionBalance(u64, Address)`) are **persistent**, not instance.
- Only fixed-size, contract-wide singletons (`Admin`, `Token`, `Platform`, `QuestionCount`, `Paused`, `FeeBps`) belong in instance storage.

When adding a new key, ask: *does the number of entries grow with usage?* If yes, it must be persistent (or temporary, if it is genuinely short-lived and safe to lose). Putting a growing collection in instance storage will eventually exceed the entry-size limit and brick the contract.

## Upgrade rules

Storage layout is part of the contract's upgrade surface. When upgrading:

- **Never** reorder or remove existing enum variants in `DataKey` / `AssetKey`; XDR discriminants are positional. Append new variants at the end.
- **Never** change the value type of an existing key in a way that breaks deserialization of already-stored values.
- Any change to a key enum or value type must be reflected in `src/test_upgrade.rs::storage_layout_is_pinned` (the golden-XDR test) and in this document.
- If a key must move between storage classes, provide a migration path; do not assume old entries will be found in the new class.

See [`docs/versioning.md`](./versioning.md) for the full upgrade and versioning policy.

## Dead / never-written variants

- **`Commit(u64, Address)`** — reserved for issue #125. It is declared in `DataKey` but is not currently written by any function. It is documented here so the layout is complete and so future work knows the slot is reserved. Do not repurpose it without updating this document and the pinned layout test.

## Related documents

- [`docs/ttl-archival.md`](./ttl-archival.md) — TTL extension and archival behavior (authoritative).
- [`docs/versioning.md`](./versioning.md) — upgrade and versioning rules.
- `src/test_upgrade.rs` — golden-XDR layout pin (`storage_layout_is_pinned`).