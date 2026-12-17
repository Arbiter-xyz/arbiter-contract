# Multi-asset settlement and admin rotation

## Asset trust boundary

The constructor (`__constructor`) allowlists the configured token as the default asset. The
admin must call `set_asset_allowed(token, true)` before any other token can
be used. `submit_asset`, `deposit_asset`, `charge_asset`, and `stake_asset`
reject every token not on that list. The allowlist is the trust boundary:
an approved token contract is trusted to implement SEP-41 honestly. Adding
an arbitrary caller-supplied token without this admin approval is never
permitted. The list is capped at 32 assets to bound instance storage. The
default token cannot be delisted.

Each question stores its token in an extension storage key; the existing
`Question` layout is unchanged. Questions created before this release have
no extension key and resolve to the initialized default token. Resolution,
refund, timeout refund, and migration all read the question's token rather
than accepting a token from the settlement caller. Worker credits, prepaid
balances, and stakes use token-scoped extension keys for non-default
assets. The default asset continues using the original keys, preserving
existing owed, balance, and stake records. On an in-place upgrade, absent
allowlist metadata is treated lazily as the initialized default asset; no
eager rewrite of existing questions or balances is required.

The token is bound once when a question opens. Its fee, rounding dust,
worker credits, and losing-worker slashes are all settled in that same
token. The one exception is a basket question (`submit_basket`): it holds
up to 8 `(token, amount)` legs, and each leg is settled in its own token
with the same rules, independently of the others. The contract never
converts between assets, and dust is kept per leg rather than pooled.
Basket questions settle through `resolve()`/`resolve_by_consensus()` and
refund through `refund()`/`refund_timeout()`. They are rejected by
`escalate`, `resolve_challengeable`, `migrate_pending`, `reopen_question`
and `preview_resolve`, because those paths only handle one asset. Stake/unbonding state is also asset-specific; a slash for a question
cannot reduce a worker's stake in another token. Removing an asset from
the allowlist blocks new submissions, deposits, charges, and stakes, but
does not block resolution, refunds, or withdrawals of existing balances.

For single-asset questions, the per-question guarantee holds: settlement
calls `settle_asset()` once, and `slash()` only ever touches that
question's token's stake. For basket questions, the guarantee is per leg,
not per question: the settlement orchestrator calls `settle_asset()` once
per leg, passing the same shared `losing_workers` list to every leg, and
each leg's `distribute_slashes()` → `slash()` is scoped to that leg's own
token. A worker who is a loser on multiple legs and has staked in multiple
of those legs' tokens will therefore be slashed independently in each
overlapping token, all under the same `question_id`. The slash cap applies
per leg (per token), not once per question, so a worker's total slash
exposure for one basket question is the sum across however many legs'
tokens they have staked in — up to 8 legs, i.e. up to 40% total versus 5%
for a single-asset question. This is intentional basket-specific behavior,
not a violation of the single-asset invariant.

For migration, the target must independently allowlist every token of the
questions being moved. `migrate_pending()` reads the source question's
stored token, and the target only imports it after its allowlist check and
the source-authorized token transfer. `get_question_token()` exposes the
binding to tooling and auditors. The existing pending-question migration
procedure remains atomic; see [migration.md](migration.md).

## Decimal handling

All `amount` values are integer native units for the token named in the
call or question. The contract never converts between decimals or between
assets. `get_asset_decimals(token)` returns the allowlisted token's SEP-41
decimals so clients can format native amounts correctly. Thus 1.25 tokens
with 6 decimals is `1_250_000`, while 1.25 tokens with 7 decimals is
`12_500_000`. Percentage fees and slashes operate on those integer units
of that same token, so no cross-asset arithmetic or decimal normalization
is involved.

The ordinary `submit`, `deposit`, `charge`, `stake`, and default-token
withdrawal methods continue to target the token configured at
initialization. Use their `_asset` variants to name an allowlisted token.
Workers and payers query balances with the corresponding `*_asset` getters
and use `touch_asset(account, token)` to extend that asset's persistent
entries.

## Admin rotation

`propose_admin_rotation(new_admin)` schedules a rotation; it does not
immediately change authority. `set_admin(new_admin)` is a deprecated alias
with identical behaviour — use `propose_admin_rotation` instead. `set_admin`
will be removed in the next breaking release.
The proposal is visible through `get_pending_admin_rotation()` and the
`admin_rotation_proposed` event, and cannot execute before
`ADMIN_ROTATION_DELAY_LEDGERS` (the same eight-day window as code upgrades).
The incumbent can cancel it during that window. Execution requires both
the incumbent admin and the proposed admin to authorize the transaction.

This protects the rotation itself against a single compromised incumbent
key silently installing a replacement: the attempted change is observable,
delayed, cancellable, and requires the successor's authorization. It is not
a multisig for ordinary admin actions. A compromised current admin can
still call other admin-gated methods during the delay; use a contract
account/multisig as the admin address when threshold authorization for
those actions is required.

### Admin rotation events

`execute_admin_rotation()` emits a single `AdminRotated { old_admin, new_admin }`
event. The older `AdminRotationExecuted { new_admin }` event is **deprecated**
and no longer emitted; it will be removed in the next breaking release.
Index `AdminRotated`, which carries both addresses, instead of
`AdminRotationExecuted`.

## Testnet adoption

For an existing deployment that supports the delayed `propose_upgrade` /
`execute_upgrade` entrypoints:

1. Build and review the v2 Wasm artifact, then upload it and verify its hash.
2. Call `propose_upgrade` with that hash. The existing contract's upgrade
   delay provides the public notice window; execute only after its
   `executable_at` ledger.
3. Verify `version() == 2` and that existing questions, balances, stakes,
   and the configured default token remain intact.
4. Call `set_asset_allowed` for each additional token, verifying
   `is_asset_allowed` and `get_asset_decimals` before directing traffic to
   it.
5. To rotate authority, call `propose_admin_rotation` with the candidate
   address, publish the proposal, monitor it through the delay, cancel if
   unexpected, or execute after the delay with both admin authorizations.
   (`set_admin` is a deprecated alias; prefer `propose_admin_rotation`.)

The code version preceding this change cannot be upgraded if it lacks the
upgrade entrypoints. In that case, deploy and initialize a v2 instance,
route new traffic there, then follow [migration.md](migration.md): upgrade-
capable sources can move pending questions after the target allowlists
their assets; v0.2.0 sources must be drained/refunded and payers resubmit.
Do not assume an instance is upgradeable; inspect its `version()` and
entrypoints first.
## Single-token compatibility and migration note

Existing single-token integrations need no migration. `submit`, `deposit`,
`charge`, `stake`, `withdraw`, and `refund` keep their signatures and target
the token set in the constructor, which is allowlisted automatically. Only
callers that want a second asset call the `*_asset` variants, after the admin
has run `set_asset_allowed(token, true)`; an unlisted token fails with
`ContractError::AssetNotAllowed`. Settlement (`resolve`, `refund`,
`refund_timeout`) reads the token stored for the question, never the instance
default, so two questions opened in different assets settle independently
(see `per_question_asset_selection_settles_two_questions_in_different_assets_independently`
in `src/test.rs`).
