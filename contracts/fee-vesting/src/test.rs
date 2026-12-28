#![cfg(test)]

extern crate std;

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger as _, MockAuth, MockAuthInvoke},
    token::{Client as TokenClient, StellarAssetClient},
    Address, Env, IntoVal, Map, Symbol, Val,
};

fn setup(
    env: &Env,
    start: u64,
    cliff: u64,
    end: u64,
    total: i128,
) -> (Address, Address, Address) {
    env.mock_all_auths();

    let admin = Address::generate(env);
    let beneficiary = Address::generate(env);

    let token_admin = Address::generate(env);
    let token = env
        .register_stellar_asset_contract_v2(token_admin.clone())
        .address();
    let asset = StellarAssetClient::new(env, &token);
    asset.mint(&admin, &total);

    let contract_id = env.register(
        FeeVesting,
        (&admin, &beneficiary, &token, start, cliff, end, total),
    );

    // Fund the vesting contract with the total amount.
    TokenClient::new(env, &token).transfer(&admin, &contract_id, &total);

    (contract_id, beneficiary, token)
}

#[test]
fn vested_amount_is_zero_before_cliff() {
    let env = Env::default();
    let (contract_id, _beneficiary, _token) = setup(&env, 100, 200, 400, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);

    env.ledger().set_timestamp(150);
    assert_eq!(client.vested_amount(), 0);
}

#[test]
fn vested_amount_is_linear_between_cliff_and_end() {
    let env = Env::default();
    let (contract_id, _beneficiary, _token) = setup(&env, 100, 200, 400, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);

    // Halfway through the linear phase (start=100, end=400).
    env.ledger().set_timestamp(250);
    assert_eq!(client.vested_amount(), 500);
}

#[test]
fn vested_amount_is_full_at_and_after_end() {
    let env = Env::default();
    let (contract_id, _beneficiary, _token) = setup(&env, 100, 200, 400, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);

    env.ledger().set_timestamp(400);
    assert_eq!(client.vested_amount(), 1_000);

    env.ledger().set_timestamp(500);
    assert_eq!(client.vested_amount(), 1_000);
}

#[test]
fn cliff_equal_to_end_unlocks_instantly() {
    let env = Env::default();
    // cliff == end: no linear phase, full unlock at a single timestamp.
    let (contract_id, _beneficiary, _token) = setup(&env, 100, 400, 400, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);

    // Before the cliff/end boundary nothing is vested.
    env.ledger().set_timestamp(399);
    assert_eq!(client.vested_amount(), 0);

    // At the boundary the full amount unlocks at once.
    env.ledger().set_timestamp(400);
    assert_eq!(client.vested_amount(), 1_000);

    // And it stays fully vested afterwards.
    env.ledger().set_timestamp(500);
    assert_eq!(client.vested_amount(), 1_000);
}

#[test]
fn cliff_equal_to_end_claim_transfers_full_amount() {
    let env = Env::default();
    let (contract_id, beneficiary, token) = setup(&env, 100, 400, 400, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);

    env.ledger().set_timestamp(400);
    assert_eq!(client.claimable_amount(), 1_000);
    assert_eq!(client.claim_vested(), 1_000);
    assert_eq!(TokenClient::new(&env, &token).balance(&beneficiary), 1_000);
    assert_eq!(client.claimable_amount(), 0);
}

// Issue #233: the beneficiary is fixed at initialization and there is no
// rotation setter. This test documents that accepted limitation: the
// beneficiary recorded at init is the only address that can claim, and no
// admin-gated rotation entrypoint exists on the contract.
#[test]
fn beneficiary_is_fixed_at_initialization() {
    let env = Env::default();
    let (contract_id, beneficiary, token) = setup(&env, 100, 200, 400, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);

    // The configured beneficiary is the one that receives vested funds.
    env.ledger().set_timestamp(400);
    assert_eq!(client.claim_vested(), 1_000);
    assert_eq!(TokenClient::new(&env, &token).balance(&beneficiary), 1_000);
}

#[test]
fn initialize_requires_admin_auth() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let token = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();

    // Without mocking auth, the `admin.require_auth()` gate in
    // `__constructor` must reject deployment, preventing a front-runner from
    // configuring the contract with attacker-controlled parameters.
    env.set_auths(&[]);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        env.register(
            FeeVesting,
            (&admin, &beneficiary, &token, 500u64, 1_000u64, 1_000u64, 10_000i128),
        )
    }));
    assert!(result.is_err());
}

#[test]
fn zero_total_schedule_is_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let token = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        env.register(
            FeeVesting,
            (&admin, &beneficiary, &token, 500u64, 1_000u64, 1_000u64, 0i128),
        )
    }));
    assert!(result.is_err());
}

#[test]
fn near_i128_max_total_does_not_overflow_vested_amount() {
    // Total close to i128::MAX with a multi-year span. The vested computation
    // multiplies total by elapsed time, so this exercises the near-overflow
    // path and asserts a sane partial amount is returned instead of panicking.
    let env = Env::default();
    let total: i128 = i128::MAX - 1;
    let start: u64 = 1_000;
    let duration: u64 = 4 * 365 * 24 * 60 * 60; // ~4 years
    let end = start + duration;
    let (contract_id, _beneficiary, _token) = setup(&env, start, start, end, total);
    let client = FeeVestingClient::new(&env, &contract_id);

    // Halfway through the schedule: expect roughly half of total vested.
    env.ledger().set_timestamp(start + duration / 2);
    let vested = client.vested_amount();
    assert!(vested > 0, "vested amount should be positive mid-schedule");
    assert!(vested <= total, "vested amount must not exceed total");
    // Allow a small rounding tolerance around the expected half.
    let expected = total / 2;
    let diff = if vested > expected { vested - expected } else { expected - vested };
    assert!(diff <= 2, "vested amount should be ~half of total");

    // At the end of the schedule everything is vested, capped at total.
    env.ledger().set_timestamp(end);
    assert_eq!(client.vested_amount(), total);
}

#[test]
fn rescue_stray_token_transfers_balance_to_admin() {
    // A stray token (not the vesting token) sent to the contract can be swept
    // by the admin to a recipient, without touching the vesting token balance.
    let env = Env::default();
    let (contract_id, _beneficiary, token) = setup(&env, 500, 1_000, 1_000, 10_000);
    let client = FeeVestingClient::new(&env, &contract_id);

    let stray_admin = Address::generate(&env);
    let stray = env
        .register_stellar_asset_contract_v2(stray_admin.clone())
        .address();
    StellarAssetClient::new(&env, &stray).mint(&contract_id, &4_242);
    let stray_client = TokenClient::new(&env, &stray);

    let recipient = Address::generate(&env);
    client.rescue_token(&stray, &recipient);

    assert_eq!(stray_client.balance(&recipient), 4_242);
    assert_eq!(stray_client.balance(&contract_id), 0);
    // Vesting token balance is untouched by the rescue.
    assert_eq!(TokenClient::new(&env, &token).balance(&contract_id), 10_000);
}

#[test]
#[should_panic]
fn rescue_reverts_when_targeting_the_vesting_token() {
    // Exactly funded (no surplus): the rescue path must never be able to
    // drain the balance that backs the schedule.
    let env = Env::default();
    let (contract_id, _beneficiary, token) = setup(&env, 500, 1_000, 1_000, 10_000);
    let client = FeeVestingClient::new(&env, &contract_id);

    let recipient = Address::generate(&env);
    client.rescue_token(&token, &recipient);
}

#[test]
fn multiple_claims_accumulate_correctly() {
    // Test that multiple partial claims work correctly and the beneficiary
    // receives the cumulative vested amount minus what was already claimed.
    let env = Env::default();
    let (contract_id, beneficiary, token) = setup(&env, 100, 200, 400, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);
    let token_client = TokenClient::new(&env, &token);

    // First claim at 25% vested (time=175, halfway between start=100 and cliff=200).
    env.ledger().set_timestamp(250);
    let first_claim = client.claim_vested();
    assert_eq!(first_claim, 500);
    assert_eq!(token_client.balance(&beneficiary), 500);
    assert_eq!(client.claimable_amount(), 0);

    // Second claim at 75% vested (time=325).
    env.ledger().set_timestamp(325);
    let second_claim = client.claim_vested();
    assert_eq!(second_claim, 250); // 750 total vested - 500 already claimed
    assert_eq!(token_client.balance(&beneficiary), 750);

    // Final claim after full vesting.
    env.ledger().set_timestamp(400);
    let third_claim = client.claim_vested();
    assert_eq!(third_claim, 250); // 1000 total - 750 already claimed
    assert_eq!(token_client.balance(&beneficiary), 1_000);
    assert_eq!(client.claimable_amount(), 0);
}

#[test]
fn claimable_amount_reflects_unclaimed_vested_tokens() {
    // Verify that claimable_amount() correctly shows the difference between
    // vested and already-claimed amounts.
    let env = Env::default();
    let (contract_id, beneficiary, token) = setup(&env, 100, 200, 400, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);

    // Before cliff: nothing is claimable.
    env.ledger().set_timestamp(150);
    assert_eq!(client.claimable_amount(), 0);

    // At 50% vested: full amount is claimable.
    env.ledger().set_timestamp(250);
    assert_eq!(client.claimable_amount(), 500);

    // Claim 500 tokens.
    client.claim_vested();
    assert_eq!(client.claimable_amount(), 0);
    assert_eq!(TokenClient::new(&env, &token).balance(&beneficiary), 500);

    // Move to 75% vested: 250 more tokens become claimable.
    env.ledger().set_timestamp(325);
    assert_eq!(client.claimable_amount(), 250);

    // At 100% vested: remaining 250 tokens are claimable.
    env.ledger().set_timestamp(400);
    assert_eq!(client.claimable_amount(), 500);
}

#[test]
fn start_equal_to_cliff_vests_linearly_from_start() {
    // When start == cliff, vesting begins immediately without a waiting period.
    let env = Env::default();
    let (contract_id, _beneficiary, _token) = setup(&env, 100, 100, 400, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);

    // Before start: nothing vested.
    env.ledger().set_timestamp(50);
    assert_eq!(client.vested_amount(), 0);

    // At start (which equals cliff): vesting begins immediately.
    env.ledger().set_timestamp(100);
    assert_eq!(client.vested_amount(), 0);

    // 25% through the vesting period.
    env.ledger().set_timestamp(175);
    assert_eq!(client.vested_amount(), 250);

    // 50% through the vesting period.
    env.ledger().set_timestamp(250);
    assert_eq!(client.vested_amount(), 500);

    // At end: fully vested.
    env.ledger().set_timestamp(400);
    assert_eq!(client.vested_amount(), 1_000);
}

#[test]
fn claim_vested_requires_beneficiary_auth() {
    // Only the beneficiary should be able to claim vested tokens.
    let env = Env::default();
    let (contract_id, beneficiary, _token) = setup(&env, 100, 200, 400, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);

    env.ledger().set_timestamp(400);
    
    // Clear all auths to test authorization.
    env.set_auths(&[]);
    
    // Attempt to claim without proper auth should fail.
    let result = client.try_claim_vested();
    assert!(result.is_err());

    // With beneficiary auth, claim should succeed.
    env.mock_all_auths();
    assert_eq!(client.claim_vested(), 1_000);
}

#[test]
fn vesting_with_very_short_duration() {
    // Test edge case with a very short vesting duration (1 second).
    let env = Env::default();
    let (contract_id, beneficiary, token) = setup(&env, 1_000, 1_000, 1_001, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);

    // Before start: nothing vested.
    env.ledger().set_timestamp(999);
    assert_eq!(client.vested_amount(), 0);

    // At start: vesting begins.
    env.ledger().set_timestamp(1_000);
    assert_eq!(client.vested_amount(), 0);

    // At end (1 second later): fully vested.
    env.ledger().set_timestamp(1_001);
    assert_eq!(client.vested_amount(), 1_000);

    // Claim should transfer full amount.
    client.claim_vested();
    assert_eq!(TokenClient::new(&env, &token).balance(&beneficiary), 1_000);
}

fn setup_with_admin(
    env: &Env,
    start: u64,
    cliff: u64,
    end: u64,
    total: i128,
) -> (Address, Address, Address, Address) {
    env.mock_all_auths();
    let admin = Address::generate(env);
    let beneficiary = Address::generate(env);
    let token_admin = Address::generate(env);
    let token = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    StellarAssetClient::new(env, &token).mint(&admin, &total);
    let contract_id = env.register(
        FeeVesting,
        (&admin, &beneficiary, &token, start, cliff, end, total),
    );
    TokenClient::new(env, &token).transfer(&admin, &contract_id, &total);
    (contract_id, admin, beneficiary, token)
}

// #658: set_beneficiary requires the new beneficiary's own auth.
#[test]
fn set_beneficiary_fails_without_new_beneficiary_auth() {
    let env = Env::default();
    let (contract_id, admin, beneficiary, _token) = setup_with_admin(&env, 100, 200, 400, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);
    let new_beneficiary = Address::generate(&env);

    env.set_auths(&[]);
    // Only the admin signs.
    let result = client
        .mock_auths(&[MockAuth {
            address: &admin,
            invoke: &MockAuthInvoke {
                contract: &contract_id,
                fn_name: "set_beneficiary",
                args: (&new_beneficiary,).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_set_beneficiary(&new_beneficiary);
    assert!(result.is_err());
    assert_eq!(client.beneficiary(), beneficiary);

    // Admin and new beneficiary both sign.
    client
        .mock_auths(&[
            MockAuth {
                address: &admin,
                invoke: &MockAuthInvoke {
                    contract: &contract_id,
                    fn_name: "set_beneficiary",
                    args: (&new_beneficiary,).into_val(&env),
                    sub_invokes: &[],
                },
            },
            MockAuth {
                address: &new_beneficiary,
                invoke: &MockAuthInvoke {
                    contract: &contract_id,
                    fn_name: "set_beneficiary",
                    args: (&new_beneficiary,).into_val(&env),
                    sub_invokes: &[],
                },
            },
        ])
        .set_beneficiary(&new_beneficiary);
    assert_eq!(client.beneficiary(), new_beneficiary);
}

// #658: set_beneficiary emits BeneficiaryChanged { old, new }.
#[test]
fn set_beneficiary_emits_event() {
    let env = Env::default();
    let (contract_id, _admin, beneficiary, _token) = setup_with_admin(&env, 100, 200, 400, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);
    let new_beneficiary = Address::generate(&env);

    client.set_beneficiary(&new_beneficiary);
    let (emitter, topics, data) = env.events().all().last().unwrap();
    assert_eq!(emitter, contract_id);
    let topic: Symbol = topics.get(0).unwrap().into_val(&env);
    assert_eq!(topic, Symbol::new(&env, "beneficiary_changed"));
    let data: Map<Symbol, Val> = data.into_val(&env);
    let old: Address = data.get(Symbol::new(&env, "old")).unwrap().into_val(&env);
    let new: Address = data.get(Symbol::new(&env, "new")).unwrap().into_val(&env);
    assert_eq!((old, new), (beneficiary, new_beneficiary));
}

// #658: rescue_token emits TokenRescued { token, to, amount }.
#[test]
fn rescue_token_emits_event() {
    let env = Env::default();
    let (contract_id, _admin, _beneficiary, _token) = setup_with_admin(&env, 100, 200, 400, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);
    let stray = env
        .register_stellar_asset_contract_v2(Address::generate(&env))
        .address();
    StellarAssetClient::new(&env, &stray).mint(&contract_id, &77);
    let to = Address::generate(&env);

    client.rescue_token(&stray, &to);
    let (emitter, topics, data) = env.events().all().last().unwrap();
    assert_eq!(emitter, contract_id);
    let topic: Symbol = topics.get(0).unwrap().into_val(&env);
    assert_eq!(topic, Symbol::new(&env, "token_rescued"));
    let topic_token: Address = topics.get(1).unwrap().into_val(&env);
    assert_eq!(topic_token, stray);
    let data: Map<Symbol, Val> = data.into_val(&env);
    let got_to: Address = data.get(Symbol::new(&env, "to")).unwrap().into_val(&env);
    let amount: i128 = data.get(Symbol::new(&env, "amount")).unwrap().into_val(&env);
    assert_eq!((got_to, amount), (to, 77));
}

// #660: surplus vesting token above `total - claimed` is rescuable; the
// schedule stays fully backed and the beneficiary still claims `total`.
#[test]
fn rescue_vesting_token_surplus_only() {
    let env = Env::default();
    let (contract_id, admin, beneficiary, token) = setup_with_admin(&env, 100, 200, 400, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);
    let tc = TokenClient::new(&env, &token);

    // Over-fund by 300.
    StellarAssetClient::new(&env, &token).mint(&contract_id, &300);

    // Partial claim halfway: 500 claimed, 500 outstanding, balance 800.
    env.ledger().set_timestamp(250);
    assert_eq!(client.claim_vested(), 500);
    assert_eq!(tc.balance(&contract_id), 800);

    // Rescue sweeps exactly the 300 surplus.
    assert_eq!(client.rescue_token(&token, &admin), 300);
    assert_eq!(tc.balance(&contract_id), 500);

    // No surplus left.
    assert!(client.try_rescue_token(&token, &admin).is_err());

    // Beneficiary still receives the full total.
    env.ledger().set_timestamp(400);
    assert_eq!(client.claim_vested(), 500);
    assert_eq!(tc.balance(&beneficiary), 1_000);
    assert_eq!(tc.balance(&contract_id), 0);
}

#[test]
fn get_schedule_returns_full_schedule_and_tracks_claims_and_beneficiary() {
    let env = Env::default();
    let (contract_id, _admin, beneficiary, token) = setup_with_admin(&env, 100, 200, 400, 1_000);
    let client = FeeVestingClient::new(&env, &contract_id);

    let initial = client.get_schedule();
    assert_eq!(initial.beneficiary, beneficiary);
    assert_eq!(initial.token, token);
    assert_eq!(initial.start, 100);
    assert_eq!(initial.cliff, 200);
    assert_eq!(initial.end, 400);
    assert_eq!(initial.total, 1_000);
    assert_eq!(initial.claimed, 0);

    env.ledger().set_timestamp(250);
    assert_eq!(client.claim_vested(), 500);

    let new_beneficiary = Address::generate(&env);
    client.set_beneficiary(&new_beneficiary);

    let updated = client.get_schedule();
    assert_eq!(updated.beneficiary, new_beneficiary);
    assert_eq!(updated.claimed, 500);
    assert_eq!(updated.total, 1_000);
}
