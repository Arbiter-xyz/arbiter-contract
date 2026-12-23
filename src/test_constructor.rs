#![cfg(test)]

//! Issue #695: cover `__constructor` argument validation and initial state.

use super::*;
use crate::test::TIMEOUT_LEDGERS;
use soroban_sdk::{testutils::Address as _, Address, Env};

fn register_token(env: &Env) -> Address {
    env.register_stellar_asset_contract_v2(Address::generate(env))
        .address()
}

#[test]
fn constructor_sets_expected_initial_state() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let platform = Address::generate(&env);
    let token = register_token(&env);

    let contract_id = env.register(
        OracleEscrow,
        (&admin, &token, &platform, &TIMEOUT_LEDGERS),
    );
    let client = OracleEscrowClient::new(&env, &contract_id);

    assert_eq!(client.get_admin(), admin);
    assert_eq!(client.get_token(), token);
    assert_eq!(client.get_platform(), platform);
    assert_eq!(client.get_timeout_ledgers(), TIMEOUT_LEDGERS);
    assert!(client.is_asset_allowed(&token));
    assert_eq!(client.get_asset_decimals(&token), 7);
    assert!(!client.is_paused());
    assert_eq!(client.list_pending(&0, &10).len(), 0);
    assert!(client.get_pending_admin_rotation().is_none());
    assert!(client.get_pending_upgrade().is_none());
    assert!(client.get_resolver().is_none());
    assert_eq!(client.version(), CONTRACT_VERSION);
}

#[test]
fn constructor_accepts_timeout_boundaries() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let platform = Address::generate(&env);
    let token = register_token(&env);

    let min_id = env.register(OracleEscrow, (&admin, &token, &platform, &1u32));
    let min_client = OracleEscrowClient::new(&env, &min_id);
    assert_eq!(min_client.get_timeout_ledgers(), 1);

    let max_id = env.register(
        OracleEscrow,
        (&admin, &token, &platform, &MAX_TIMEOUT_LEDGERS),
    );
    let max_client = OracleEscrowClient::new(&env, &max_id);
    assert_eq!(max_client.get_timeout_ledgers(), MAX_TIMEOUT_LEDGERS);
}

#[test]
fn constructor_rejects_zero_and_above_max_timeout() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let platform = Address::generate(&env);
    let token = register_token(&env);
    let contract_id = env.register(OracleEscrow, ());

    let zero_res = env.as_contract(&contract_id, || {
        OracleEscrow::__constructor(env.clone(), admin.clone(), token.clone(), platform.clone(), 0)
    });
    assert_eq!(zero_res, Err(ContractError::InvalidTimeout));

    let over_max_res = env.as_contract(&contract_id, || {
        OracleEscrow::__constructor(
            env.clone(),
            admin.clone(),
            token.clone(),
            platform.clone(),
            MAX_TIMEOUT_LEDGERS + 1,
        )
    });
    assert_eq!(over_max_res, Err(ContractError::InvalidTimeout));

    let u32_max_res = env.as_contract(&contract_id, || {
        OracleEscrow::__constructor(
            env.clone(),
            admin.clone(),
            token.clone(),
            platform.clone(),
            u32::MAX,
        )
    });
    assert_eq!(u32_max_res, Err(ContractError::InvalidTimeout));
}

#[test]
#[should_panic]
fn register_panics_when_constructor_timeout_is_zero() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let platform = Address::generate(&env);
    let token = register_token(&env);

    let _ = env.register(OracleEscrow, (&admin, &token, &platform, &0u32));
}

#[test]
#[should_panic]
fn register_panics_when_constructor_timeout_exceeds_max() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let platform = Address::generate(&env);
    let token = register_token(&env);

    let _ = env.register(
        OracleEscrow,
        (&admin, &token, &platform, &(MAX_TIMEOUT_LEDGERS + 1)),
    );
}
