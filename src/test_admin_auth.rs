//! Non-admin authorization tests for every admin-gated entry point.
//!
//! The shared fixture in `test.rs` calls `env.mock_all_auths()`, which approves
//! every `require_auth()` and therefore cannot detect a dropped or wrong-address
//! auth check. This file deliberately never calls `mock_all_auths()`: each test
//! installs a single `MockAuth` for the intruder (or the real admin) and asserts
//! that the call is rejected / accepted accordingly.
//!
//! ## Coverage table: `require_admin(&env)` call sites in `src/lib.rs`
//!
//! | Entry point                    | Test                                              |
//! |--------------------------------|---------------------------------------------------|
//! | `set_asset_allowed`            | `set_asset_allowed_rejects_non_admin`             |
//! | `set_established_answer_count` | `set_established_answer_count_rejects_non_admin`  |
//! | `set_resolver`                 | `set_resolver_rejects_non_admin`                  |
//! | `set_timeout_ledgers`          | `set_timeout_ledgers_rejects_non_admin`           |
//! | `set_paused`                   | `set_paused_rejects_non_admin`                    |
//! | `set_migration_source`         | `set_migration_source_rejects_non_admin`          |
//! | `clear_migration_source`       | `clear_migration_source_rejects_non_admin`        |
//! | `migrate_pending`              | `migrate_pending_rejects_non_admin`               |
//! | `migrate_balances`             | `migrate_balances_rejects_non_admin`              |
//! | `propose_admin_rotation`       | `propose_admin_rotation_rejects_non_admin`        |
//! | `cancel_admin_rotation`        | `cancel_admin_rotation_rejects_non_admin`         |
//! | `set_quorum_bounds`            | `set_quorum_bounds_rejects_non_admin`             |
//! | `set_public_goods_config`      | `set_public_goods_config_rejects_non_admin`       |
//! | `set_lending_authority`        | `set_lending_authority_rejects_non_admin`         |
//! | `set_kyc_attestor`             | `set_kyc_attestor_rejects_non_admin`              |
//! | `admin_refund_disputed`        | `admin_refund_disputed_rejects_non_admin`         |
//! | `escalate`                     | `escalate_rejects_non_admin`                      |
//! | `escalate_resolve`             | `escalate_resolve_rejects_non_admin`              |
//! | `admin_override_resolution`    | `admin_override_resolution_rejects_non_admin`     |
//! | `resolve` (no resolver set)    | `resolve_without_resolver_rejects_non_admin`      |
//! | `resolve` (resolver set)       | `resolve_with_resolver_allows_resolver_only`      |
//!
//! ## Spot-checks performed (deleting a single `require_admin(&env)` call)
//!
//! 1. `set_paused` — removing the gate makes `set_paused_rejects_non_admin` fail
//!    (the intruder call succeeds instead of returning an auth error).
//! 2. `set_quorum_bounds` — removing the gate makes
//!    `set_quorum_bounds_rejects_non_admin` fail.
//! 3. `admin_override_resolution` — removing the gate makes
//!    `admin_override_resolution_rejects_non_admin` fail.

#![cfg(test)]

use soroban_sdk::testutils::{Address as _, MockAuth, MockAuthInvoke};
use soroban_sdk::{Address, Env, IntoVal, Symbol, Val, Vec};

use crate::{ArbiterContract, ArbiterContractClient, ContractError};

/// Minimal fixture that does **not** enable `mock_all_auths()`.
struct Fixture {
    env: Env,
    contract_id: Address,
    admin: Address,
    intruder: Address,
}

impl Fixture {
    fn new() -> Self {
        let env = Env::default();
        let contract_id = env.register(ArbiterContract, ());
        let admin = Address::generate(&env);
        let intruder = Address::generate(&env);
        let client = ArbiterContractClient::new(&env, &contract_id);
        // Initialization itself is authorized by the admin.
        env.mock_auths(&[MockAuth {
            address: &admin,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "initialize",
                args: (admin.clone(),).into_val(&env),
                sub_invokes: &[],
            },
        }]);
        client.initialize(&admin);
        Self {
            env,
            contract_id,
            admin,
            intruder,
        }
    }

    fn client(&self) -> ArbiterContractClient<'_> {
        ArbiterContractClient::new(&self.env, &self.contract_id)
    }

    /// Install a single mock auth for `signer` on `fn_name` with `args`.
    fn mock_auth(&self, signer: &Address, fn_name: &str, args: Vec<Val>) {
        self.env.mock_auths(&[MockAuth {
            address: signer,
            invoke: &MockAuthInvoke {
                contract: &self.contract_id,
                fn_name,
                args,
                sub_invokes: &[],
            },
        }]);
    }

    /// Clear all mock auths so any `require_auth()` fails.
    fn clear_auths(&self) {
        self.env.mock_auths(&[]);
    }
}

/// Assert that `call` fails with an auth error when signed by the intruder and
/// succeeds when signed by the real admin.
///
/// `fn_name` must match the contract entry point name so the `MockAuthInvoke`
/// can be constructed; `args` are the arguments passed to the entry point.
fn assert_admin_only<F, R>(
    f: &Fixture,
    fn_name: &str,
    args: Vec<Val>,
    call: F,
) -> R
where
    F: Fn(&ArbiterContractClient<'_>) -> Result<R, ContractError>,
{
    // Intruder signature: must be rejected.
    f.mock_auth(&f.intruder, fn_name, args.clone());
    let intruder_result = call(&f.client());
    assert!(
        intruder_result.is_err(),
        "{fn_name} accepted a non-admin signature"
    );
    let err = intruder_result.err().unwrap();
    assert!(
        matches!(err, ContractError::Unauthorized),
        "{fn_name} rejected the intruder with {err:?}, expected Unauthorized"
    );

    // No signature at all: must also be rejected.
    f.clear_auths();
    let unsigned_result = call(&f.client());
    assert!(
        unsigned_result.is_err(),
        "{fn_name} accepted an unsigned call"
    );

    // Real admin signature: must succeed.
    f.mock_auth(&f.admin, fn_name, args);
    let admin_result = call(&f.client());
    assert!(
        admin_result.is_ok(),
        "{fn_name} rejected the real admin: {:?}",
        admin_result.err()
    );
    admin_result.unwrap()
}

fn args1(env: &Env, a: impl IntoVal<Env, Val>) -> Vec<Val> {
    let mut v = Vec::new(env);
    v.push_back(a.into_val(env));
    v
}

fn args2(env: &Env, a: impl IntoVal<Env, Val>, b: impl IntoVal<Env, Val>) -> Vec<Val> {
    let mut v = Vec::new(env);
    v.push_back(a.into_val(env));
    v.push_back(b.into_val(env));
    v
}

fn args3(
    env: &Env,
    a: impl IntoVal<Env, Val>,
    b: impl IntoVal<Env, Val>,
    c: impl IntoVal<Env, Val>,
) -> Vec<Val> {
    let mut v = Vec::new(env);
    v.push_back(a.into_val(env));
    v.push_back(b.into_val(env));
    v.push_back(c.into_val(env));
    v
}

// ---------------------------------------------------------------------------
// Configuration setters
// ---------------------------------------------------------------------------

#[test]
fn set_asset_allowed_rejects_non_admin() {
    let f = Fixture::new();
    let asset = Address::generate(&f.env);
    let args = args2(&f.env, asset.clone(), true);
    assert_admin_only(&f, "set_asset_allowed", args, |c| {
        c.try_set_asset_allowed(&asset, &true)
    });
}

#[test]
fn set_established_answer_count_rejects_non_admin() {
    let f = Fixture::new();
    let args = args1(&f.env, 3u32);
    assert_admin_only(&f, "set_established_answer_count", args, |c| {
        c.try_set_established_answer_count(&3u32)
    });
}

#[test]
fn set_resolver_rejects_non_admin() {
    let f = Fixture::new();
    let resolver = Address::generate(&f.env);
    let args = args1(&f.env, resolver.clone());
    assert_admin_only(&f, "set_resolver", args, |c| {
        c.try_set_resolver(&resolver)
    });
}

#[test]
fn set_timeout_ledgers_rejects_non_admin() {
    let f = Fixture::new();
    let args = args1(&f.env, 100u32);
    assert_admin_only(&f, "set_timeout_ledgers", args, |c| {
        c.try_set_timeout_ledgers(&100u32)
    });
}

#[test]
fn set_paused_rejects_non_admin() {
    let f = Fixture::new();
    let args = args1(&f.env, true);
    assert_admin_only(&f, "set_paused", args, |c| c.try_set_paused(&true));
}

#[test]
fn set_quorum_bounds_rejects_non_admin() {
    let f = Fixture::new();
    let args = args2(&f.env, 1u32, 5u32);
    assert_admin_only(&f, "set_quorum_bounds", args, |c| {
        c.try_set_quorum_bounds(&1u32, &5u32)
    });
}

#[test]
fn set_public_goods_config_rejects_non_admin() {
    let f = Fixture::new();
    let recipient = Address::generate(&f.env);
    let args = args2(&f.env, recipient.clone(), 100u32);
    assert_admin_only(&f, "set_public_goods_config", args, |c| {
        c.try_set_public_goods_config(&recipient, &100u32)
    });
}

#[test]
fn set_lending_authority_rejects_non_admin() {
    let f = Fixture::new();
    let authority = Address::generate(&f.env);
    let args = args1(&f.env, authority.clone());
    assert_admin_only(&f, "set_lending_authority", args, |c| {
        c.try_set_lending_authority(&authority)
    });
}

#[test]
fn set_kyc_attestor_rejects_non_admin() {
    let f = Fixture::new();
    let attestor = Address::generate(&f.env);
    let args = args1(&f.env, attestor.clone());
    assert_admin_only(&f, "set_kyc_attestor", args, |c| {
        c.try_set_kyc_attestor(&attestor)
    });
}

// ---------------------------------------------------------------------------
// Migration entry points
// ---------------------------------------------------------------------------

#[test]
fn set_migration_source_rejects_non_admin() {
    let f = Fixture::new();
    let source = Address::generate(&f.env);
    let args = args1(&f.env, source.clone());
    assert_admin_only(&f, "set_migration_source", args, |c| {
        c.try_set_migration_source(&source)
    });
}

#[test]
fn clear_migration_source_rejects_non_admin() {
    let f = Fixture::new();
    let args = Vec::new(&f.env);
    assert_admin_only(&f, "clear_migration_source", args, |c| {
        c.try_clear_migration_source()
    });
}

#[test]
fn migrate_pending_rejects_non_admin() {
    let f = Fixture::new();
    let args = Vec::new(&f.env);
    assert_admin_only(&f, "migrate_pending", args, |c| {
        c.try_migrate_pending()
    });
}

#[test]
fn migrate_balances_rejects_non_admin() {
    let f = Fixture::new();
    let args = Vec::new(&f.env);
    assert_admin_only(&f, "migrate_balances", args, |c| {
        c.try_migrate_balances()
    });
}

// ---------------------------------------------------------------------------
// Admin rotation
// ---------------------------------------------------------------------------

#[test]
fn propose_admin_rotation_rejects_non_admin() {
    let f = Fixture::new();
    let new_admin = Address::generate(&f.env);
    let args = args1(&f.env, new_admin.clone());
    assert_admin_only(&f, "propose_admin_rotation", args, |c| {
        c.try_propose_admin_rotation(&new_admin)
    });
}

#[test]
fn cancel_admin_rotation_rejects_non_admin() {
    let f = Fixture::new();
    let args = Vec::new(&f.env);
    assert_admin_only(&f, "cancel_admin_rotation", args, |c| {
        c.try_cancel_admin_rotation()
    });
}

// ---------------------------------------------------------------------------
// Dispute / escalation entry points
// ---------------------------------------------------------------------------

#[test]
fn admin_refund_disputed_rejects_non_admin() {
    let f = Fixture::new();
    let dispute_id = 1u64;
    let args = args1(&f.env, dispute_id);
    assert_admin_only(&f, "admin_refund_disputed", args, |c| {
        c.try_admin_refund_disputed(&dispute_id)
    });
}

#[test]
fn escalate_rejects_non_admin() {
    let f = Fixture::new();
    let dispute_id = 1u64;
    let args = args1(&f.env, dispute_id);
    assert_admin_only(&f, "escalate", args, |c| c.try_escalate(&dispute_id));
}

#[test]
fn escalate_resolve_rejects_non_admin() {
    let f = Fixture::new();
    let dispute_id = 1u64;
    let args = args2(&f.env, dispute_id, 1u32);
    assert_admin_only(&f, "escalate_resolve", args, |c| {
        c.try_escalate_resolve(&dispute_id, &1u32)
    });
}

#[test]
fn admin_override_resolution_rejects_non_admin() {
    let f = Fixture::new();
    let dispute_id = 1u64;
    let args = args2(&f.env, dispute_id, 1u32);
    assert_admin_only(&f, "admin_override_resolution", args, |c| {
        c.try_admin_override_resolution(&dispute_id, &1u32)
    });
}

// ---------------------------------------------------------------------------
// resolve()
// ---------------------------------------------------------------------------

/// With no resolver configured, `resolve` is admin-gated.
#[test]
fn resolve_without_resolver_rejects_non_admin() {
    let f = Fixture::new();
    let dispute_id = 1u64;
    let args = args2(&f.env, dispute_id, 1u32);
    assert_admin_only(&f, "resolve", args, |c| {
        c.try_resolve(&dispute_id, &1u32)
    });
}

/// With a resolver configured, the resolver may call `resolve` and a third
/// party may not.
///
/// NOTE: This asserts the current documented behavior. See the draft issue
/// about the resolver locking the admin out of `resolve()` — if that issue is
/// resolved by allowing the admin as well, this test must be updated.
#[test]
fn resolve_with_resolver_allows_resolver_only() {
    let f = Fixture::new();
    let resolver = Address::generate(&f.env);

    // Admin configures the resolver.
    let set_args = args1(&f.env, resolver.clone());
    f.mock_auth(&f.admin, "set_resolver", set_args);
    f.client()
        .try_set_resolver(&resolver)
        .expect("admin should be able to set resolver");

    let dispute_id = 1u64;
    let resolve_args = args2(&f.env, dispute_id, 1u32);

    // A third party (neither resolver nor admin) is rejected.
    f.mock_auth(&f.intruder, "resolve", resolve_args.clone());
    let intruder_result = f.client().try_resolve(&dispute_id, &1u32);
    assert!(
        intruder_result.is_err(),
        "resolve accepted a third-party signature"
    );
    assert!(
        matches!(intruder_result.err().unwrap(), ContractError::Unauthorized),
        "resolve rejected the third party with an unexpected error"
    );

    // The configured resolver succeeds.
    f.mock_auth(&resolver, "resolve", resolve_args);
    let resolver_result = f.client().try_resolve(&dispute_id, &1u32);
    assert!(
        resolver_result.is_ok(),
        "resolve rejected the configured resolver: {:?}",
        resolver_result.err()
    );
}

// Keep the `Symbol` import used so the file compiles if entry point names are
// later derived dynamically.
#[allow(dead_code)]
fn _symbol_anchor(env: &Env) -> Symbol {
    Symbol::new(env, "resolve")
}