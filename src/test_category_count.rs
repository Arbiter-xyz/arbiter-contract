//! Tests for `submit_with_category()` and `get_category_count()`.
//!
//! The category counter (`DataKey::CategoryCount`) is bumped inside
//! `open_question()` whenever a submission carries a category, and is read
//! through the public `get_category_count()` view. These tests pin down the
//! entry point, the view, and the counter's lifetime semantics.

extern crate std;

use crate::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger},
    token::{StellarAssetClient, TokenClient},
    Address, Env, Symbol,
};

/// Deploy a fresh Stellar asset contract and mint `amount` to `recipient`.
fn setup_token(env: &Env, recipient: &Address, amount: i128) -> Address {
    let admin = Address::generate(env);
    let token_id = env.register_stellar_asset_contract_v2(admin.clone());
    let token = token_id.address();
    StellarAssetClient::new(env, &token).mint(recipient, &amount);
    token
}

/// Register the contract and return `(contract_id, client)`.
fn setup(env: &Env) -> (Address, ArbiterContractClient<'_>) {
    let contract_id = env.register(ArbiterContract, ());
    let client = ArbiterContractClient::new(env, &contract_id);
    (contract_id, client)
}

/// Create a question owned by a fresh asker and return its id.
fn create_question(env: &Env, client: &ArbiterContractClient<'_>, token: &Address) -> u64 {
    let asker = Address::generate(env);
    StellarAssetClient::new(env, token).mint(&asker, &1_000_000);
    client.create_question(
        &asker,
        &Symbol::new(env, "title"),
        &Symbol::new(env, "desc"),
        &Symbol::new(env, "answer"),
        &1_000,
        token,
        &None,
    )
}

#[test]
fn unknown_category_reads_zero() {
    let env = Env::default();
    env.mock_all_auths();
    let (_contract_id, client) = setup(&env);

    // A category that has never been used must read as zero, not panic.
    assert_eq!(client.get_category_count(&Symbol::new(&env, "never_used")), 0);
    assert_eq!(client.get_category_count(&Symbol::new(&env, "other")), 0);
}

#[test]
fn submit_with_category_increments_its_category_only() {
    let env = Env::default();
    env.mock_all_auths();
    let (_contract_id, client) = setup(&env);

    let payer = Address::generate(&env);
    let token = setup_token(&env, &payer, 1_000_000);
    let question_id = create_question(&env, &client, &token);

    let cat = Symbol::new(&env, "science");
    let other = Symbol::new(&env, "sports");

    assert_eq!(client.get_category_count(&cat), 0);
    assert_eq!(client.get_category_count(&other), 0);

    client.submit_with_category(&payer, &question_id, &1_000, &cat);

    assert_eq!(client.get_category_count(&cat), 1);
    // The untouched category must remain at zero.
    assert_eq!(client.get_category_count(&other), 0);
}

#[test]
fn two_categories_count_independently() {
    let env = Env::default();
    env.mock_all_auths();
    let (_contract_id, client) = setup(&env);

    let payer = Address::generate(&env);
    let token = setup_token(&env, &payer, 1_000_000);
    let question_id = create_question(&env, &client, &token);

    let cat_a = Symbol::new(&env, "alpha");
    let cat_b = Symbol::new(&env, "beta");

    client.submit_with_category(&payer, &question_id, &1_000, &cat_a);
    client.submit_with_category(&payer, &question_id, &1_000, &cat_a);
    client.submit_with_category(&payer, &question_id, &1_000, &cat_b);

    assert_eq!(client.get_category_count(&cat_a), 2);
    assert_eq!(client.get_category_count(&cat_b), 1);
}

#[test]
fn plain_submit_does_not_touch_any_category() {
    let env = Env::default();
    env.mock_all_auths();
    let (_contract_id, client) = setup(&env);

    let payer = Address::generate(&env);
    let token = setup_token(&env, &payer, 1_000_000);
    let question_id = create_question(&env, &client, &token);

    let cat = Symbol::new(&env, "science");

    // A plain submit carries no category, so no counter may move.
    client.submit(&payer, &question_id, &1_000);

    assert_eq!(client.get_category_count(&cat), 0);
    assert_eq!(client.get_category_count(&Symbol::new(&env, "anything")), 0);
}

#[test]
fn failed_submit_with_category_does_not_increment() {
    let env = Env::default();
    env.mock_all_auths();
    let (_contract_id, client) = setup(&env);

    let payer = Address::generate(&env);
    let token = setup_token(&env, &payer, 1_000_000);
    let question_id = create_question(&env, &client, &token);

    let cat = Symbol::new(&env, "science");

    // Zero amount must be rejected and must not bump the counter.
    let zero_result = client.try_submit_with_category(&payer, &question_id, &0, &cat);
    assert!(zero_result.is_err());
    assert_eq!(client.get_category_count(&cat), 0);

    // A successful submission bumps the counter exactly once.
    client.submit_with_category(&payer, &question_id, &1_000, &cat);
    assert_eq!(client.get_category_count(&cat), 1);

    // A duplicate submission id must be rejected and must not bump again.
    let dup_result = client.try_submit_with_category(&payer, &question_id, &1_000, &cat);
    assert!(dup_result.is_err());
    assert_eq!(client.get_category_count(&cat), 1);
}

#[test]
fn refund_or_resolve_does_not_decrement() {
    let env = Env::default();
    env.mock_all_auths();
    let (_contract_id, client) = setup(&env);

    let payer = Address::generate(&env);
    let token = setup_token(&env, &payer, 1_000_000);
    let question_id = create_question(&env, &client, &token);

    let cat = Symbol::new(&env, "science");

    client.submit_with_category(&payer, &question_id, &1_000, &cat);
    assert_eq!(client.get_category_count(&cat), 1);

    // The counter is a lifetime counter of submissions made in a category,
    // not a count of currently-open submissions. Resolving the question must
    // therefore leave the counter untouched.
    let asker = Address::generate(&env);
    let _ = asker;
    client.resolve(&question_id, &Symbol::new(&env, "answer"));

    assert_eq!(client.get_category_count(&cat), 1);
}

#[test]
fn category_count_survives_ttl_extension() {
    let env = Env::default();
    env.mock_all_auths();
    let (_contract_id, client) = setup(&env);

    let payer = Address::generate(&env);
    let token = setup_token(&env, &payer, 1_000_000);
    let question_id = create_question(&env, &client, &token);

    let cat = Symbol::new(&env, "science");

    client.submit_with_category(&payer, &question_id, &1_000, &cat);
    assert_eq!(client.get_category_count(&cat), 1);

    // Advance the ledger well past the default persistent TTL threshold, then
    // extend the question's TTL and confirm the category counter is still
    // readable with its value intact.
    env.ledger().with_mut(|li| {
        li.sequence_number += 100_000;
    });

    client.touch_question(&question_id);

    assert_eq!(client.get_category_count(&cat), 1);
}