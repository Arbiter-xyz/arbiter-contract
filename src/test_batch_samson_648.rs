//! #648 constructor event, #650 schema-hash getter, #653 category counter.

extern crate std;

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Events as _},
    Map, Val,
};

const TIMEOUT: u32 = 1_000;
const AMOUNT: i128 = 1_000_000;

fn deploy(env: &Env) -> (Address, Address, Address, Address) {
    env.mock_all_auths();
    let token = env
        .register_stellar_asset_contract_v2(Address::generate(env))
        .address();
    let admin = Address::generate(env);
    let platform = Address::generate(env);
    let id = env.register(
        OracleEscrow,
        (admin.clone(), token.clone(), platform.clone(), TIMEOUT),
    );
    (id, admin, token, platform)
}

#[test]
fn constructor_emits_exactly_one_contract_initialized_event() {
    let env = Env::default();
    let (id, admin, token, platform) = deploy(&env);

    let mut found = std::vec::Vec::new();
    for (contract, topics, data) in env.events().all().iter() {
        if contract != id {
            continue;
        }
        let name: Symbol = topics.get(0).unwrap().into_val(&env);
        if name == Symbol::new(&env, "contract_initialized") {
            found.push(data);
        }
    }
    assert_eq!(found.len(), 1);
    let data: Map<Symbol, Val> = found[0].into_val(&env);
    let get_addr = |k: &str| -> Address { data.get(Symbol::new(&env, k)).unwrap().into_val(&env) };
    assert_eq!(get_addr("admin"), admin);
    assert_eq!(get_addr("token"), token.clone());
    assert_eq!(get_addr("platform"), platform);
    let timeout: u32 = data.get(Symbol::new(&env, "timeout_ledgers")).unwrap().into_val(&env);
    assert_eq!(timeout, TIMEOUT);
    let decimals: u32 = data.get(Symbol::new(&env, "decimals")).unwrap().into_val(&env);
    assert_eq!(decimals, token::Client::new(&env, &token).decimals());
}

#[test]
fn get_question_schema_hash_returns_commitment_or_none() {
    let env = Env::default();
    let (id, _admin, token, _platform) = deploy(&env);
    let c = OracleEscrowClient::new(&env, &id);
    let payer = Address::generate(&env);
    token::StellarAssetClient::new(&env, &token).mint(&payer, &(AMOUNT * 2));

    let hash = BytesN::from_array(&env, &[7u8; 32]);
    c.submit_with_schema_hash(&payer, &1, &AMOUNT, &hash);
    c.submit(&payer, &2, &AMOUNT);

    assert_eq!(c.get_question_schema_hash(&1), Some(hash));
    assert_eq!(c.get_question_schema_hash(&2), None);
    assert_eq!(c.get_question_schema_hash(&99), None);
}

#[test]
fn category_count_counts_submit_with_category_calls() {
    let env = Env::default();
    let (id, _admin, token, _platform) = deploy(&env);
    let c = OracleEscrowClient::new(&env, &id);
    let payer = Address::generate(&env);
    token::StellarAssetClient::new(&env, &token).mint(&payer, &(AMOUNT * 2));

    let cat = Symbol::new(&env, "sports");
    assert_eq!(c.get_category_count(&cat), 0);
    c.submit_with_category(&payer, &1, &AMOUNT, &cat);
    c.submit_with_category(&payer, &2, &AMOUNT, &cat);
    assert_eq!(c.get_category_count(&cat), 2);
    assert_eq!(c.get_category_count(&Symbol::new(&env, "other")), 0);
}
