#![cfg(test)]

use super::*;
use soroban_sdk::{
    testutils::{storage::Instance as _, Address as _, Ledger as _},
    token::StellarAssetClient,
    Address, Env,
};

fn instance_ttl(env: &Env, id: &Address) -> u32 {
    env.as_contract(id, || env.storage().instance().get_ttl())
}

fn deploy(env: &Env) -> (Address, Address) {
    env.mock_all_auths();
    let admin = Address::generate(env);
    let beneficiary = Address::generate(env);
    let token = env
        .register_stellar_asset_contract_v2(Address::generate(env))
        .address();
    let total: i128 = 1_000;
    let id = env.register(
        FeeVesting,
        (admin, beneficiary, token.clone(), 0u64, 0u64, 100u64, total),
    );
    StellarAssetClient::new(env, &token).mint(&id, &total);
    (id, token)
}

#[test]
fn constructor_extends_instance_ttl_to_target() {
    let env = Env::default();
    let (id, _) = deploy(&env);
    assert!(instance_ttl(&env, &id) >= INSTANCE_TTL_THRESHOLD);
}

#[test]
fn state_changing_calls_re_extend_instance_ttl() {
    let env = Env::default();
    let (id, _) = deploy(&env);
    let client = FeeVestingClient::new(&env, &id);

    env.ledger().with_mut(|li| {
        li.sequence_number += 2 * DAY_LEDGERS;
        li.timestamp = 50;
    });
    client.claim_vested();
    assert!(instance_ttl(&env, &id) >= INSTANCE_TTL_THRESHOLD);

    env.ledger().with_mut(|li| li.sequence_number += 2 * DAY_LEDGERS);
    client.set_beneficiary(&Address::generate(&env));
    assert!(instance_ttl(&env, &id) >= INSTANCE_TTL_THRESHOLD);

    env.ledger().with_mut(|li| li.sequence_number += 2 * DAY_LEDGERS);
    client.touch();
    assert!(instance_ttl(&env, &id) >= INSTANCE_TTL_THRESHOLD);
}
