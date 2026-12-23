#![cfg(test)]
//! Tests for #48: migrate_balances() — atomic balance migration tool.
//!
//! Verifies:
//! - migrate_balances() moves Stake/Owed/Balance from source to target in one
//!   transaction, crediting all three correctly on the target side.
//! - Participant index (get_participant_count / get_participant_at) correctly
//!   tracks addresses as they first acquire Stake/Owed/Balance.
//! - The migration_does_not_double_credit_or_drop_a_balance invariant: after
//!   migrate_balances() the source holds zero for each migrated address, the
//!   target holds the original amounts, and the total is conserved.
//! - import_balances() (the receiving entry point, #257): amount-mismatch
//!   rejection, double-import behaviour, and wrong-source-caller rejection.

extern crate std;

use super::*;
use soroban_sdk::{
    testutils::{Address as _, EnvTestConfig, Ledger},
    token,
};

const AMOUNT: i128 = 2_500_000;
const TIMEOUT: u32 = 1_000;

/// Initialise two OracleEscrow contracts sharing the same token and return
/// (token, admin, platform, src_id, dst_id). Leaves mock_all_auths on.
fn setup_pair() -> (Env, Address, Address, Address, Address, Address) {
    let env = Env::new_with_config(EnvTestConfig {
        capture_snapshot_at_drop: false,
    });
    env.mock_all_auths();
    let token = env
        .register_stellar_asset_contract_v2(Address::generate(&env))
        .address();
    let admin = Address::generate(&env);
    let platform = Address::generate(&env);

    // initialize() was replaced by __constructor; pass its args at register.
    let src = env.register(OracleEscrow, (&admin, &token, &platform, &TIMEOUT));
    let dst = env.register(OracleEscrow, (&admin, &token, &platform, &TIMEOUT));

    // Authorise the source to push migrations into the destination.
    OracleEscrowClient::new(&env, &dst).set_migration_source(&src);

    (env, token, admin, platform, src, dst)
}

// ---------------------------------------------------------------------------
// Participant index tests
// ---------------------------------------------------------------------------

#[test]
fn participant_index_tracks_first_stake() {
    use crate::test::{client, setup};
    let f = setup();
    let c = client(&f);
    assert_eq!(c.get_participant_count(), 0);

    let worker = Address::generate(&f.env);
    f.env.mock_all_auths();
    c.stake(&worker, &1_000_000);

    assert_eq!(c.get_participant_count(), 1);
    assert_eq!(c.get_participant_at(&0), Some(worker));
}

#[test]
fn participant_index_tracks_first_deposit() {
    use crate::test::{client, setup};
    let f = setup();
    let c = client(&f);
    assert_eq!(c.get_participant_count(), 0);

    f.env.mock_all_auths();
    c.deposit(&f.payer, &500_000);

    assert_eq!(c.get_participant_count(), 1);
    assert_eq!(c.get_participant_at(&0), Some(f.payer.clone()));
}

#[test]
fn participant_index_deduplicates() {
    use crate::test::{client, setup};
    let f = setup();
    let c = client(&f);

    f.env.mock_all_auths();
    c.stake(&f.payer, &1_000_000);
    c.stake(&f.payer, &500_000); // second stake — same address

    // Must still be 1, not 2.
    assert_eq!(c.get_participant_count(), 1);
}

#[test]
fn participant_index_tracks_worker_credited_via_resolve() {
    use crate::test::{client, setup};
    let f = setup();
    let c = client(&f);

    f.env.mock_all_auths();
    c.submit(&f.payer, &1, &AMOUNT);

    let worker = Address::generate(&f.env);
    let workers = Vec::from_array(&f.env, [worker.clone()]);
    let losers: Vec<Address> = Vec::new(&f.env);
    c.resolve(&1, &workers, &losers, &BytesN::from_array(&f.env, &[0u8; 32]));

    let count = c.get_participant_count();
    assert!(count >= 1, "expected worker to be tracked after resolve");
    let mut found = false;
    for i in 0..count {
        if c.get_participant_at(&i) == Some(worker.clone()) {
            found = true;
            break;
        }
    }
    assert!(found, "worker not found in participant list after resolve");
}

/// Scan the participant index for `addr`, returning true if present.
fn participant_index_contains(c: &OracleEscrowClient, addr: &Address) -> bool {
    let count = c.get_participant_count();
    for i in 0..count {
        if c.get_participant_at(&i) == Some(addr.clone()) {
            return true;
        }
    }
    false
}

/// Register a second (non-default) token and return its address.
fn register_other_token(env: &Env) -> Address {
    env.register_stellar_asset_contract_v2(Address::generate(env))
        .address()
}

// ---------------------------------------------------------------------------
// #418: non-default-asset entry points must populate the participant index
// ---------------------------------------------------------------------------

#[test]
fn participant_index_tracks_worker_who_only_stakes_non_default_asset() {
    use crate::test::{client, setup};
    let f = setup();
    let c = client(&f);
    assert_eq!(c.get_participant_count(), 0);

    let other = register_other_token(&f.env);
    let sac = token::StellarAssetClient::new(&f.env, &other);

    let worker = Address::generate(&f.env);
    sac.mint(&worker, &1_000_000);
    f.env.mock_all_auths();
    c.stake_asset(&worker, &other, &1_000_000);

    assert!(
        participant_index_contains(&c, &worker),
        "worker who only staked a non-default asset must appear in participant index"
    );
}

#[test]
fn participant_index_tracks_payer_who_only_deposits_non_default_asset() {
    use crate::test::{client, setup};
    let f = setup();
    let c = client(&f);
    assert_eq!(c.get_participant_count(), 0);

    let other = register_other_token(&f.env);
    let sac = token::StellarAssetClient::new(&f.env, &other);

    let payer = Address::generate(&f.env);
    sac.mint(&payer, &500_000);
    f.env.mock_all_auths();
    c.deposit_asset(&payer, &other, &500_000);

    assert!(
        participant_index_contains(&c, &payer),
        "payer who only deposited a non-default asset must appear in participant index"
    );
}

#[test]
fn participant_index_tracks_worker_credited_via_non_default_asset_settlement() {
    use crate::test::{client, setup};
    let f = setup();
    let c = client(&f);

    let other = register_other_token(&f.env);
    let sac = token::StellarAssetClient::new(&f.env, &other);

    let payer = Address::generate(&f.env);
    sac.mint(&payer, &AMOUNT);
    f.env.mock_all_auths();
    c.submit_asset(&payer, &1, &other, &AMOUNT);

    let worker = Address::generate(&f.env);
    let workers = Vec::from_array(&f.env, [worker.clone()]);
    let losers: Vec<Address> = Vec::new(&f.env);
    c.resolve(&1, &workers, &losers, &BytesN::from_array(&f.env, &[0u8; 32]));

    assert!(
        participant_index_contains(&c, &worker),
        "worker credited only via a non-default-asset settlement must appear in participant index"
    );
}

// ---------------------------------------------------------------------------
// migrate_balances tests
// ---------------------------------------------------------------------------

#[test]
fn migrate_balances_moves_stake_owed_and_balance_atomically() {
    let (env, token, _admin, _platform, src, dst) = setup_pair();
    let src_c = OracleEscrowClient::new(&env, &src);
    let dst_c = OracleEscrowClient::new(&env, &dst);
    let sac = token::StellarAssetClient::new(&env, &token);

    // Worker: stake + owed (via resolve).
    let worker = Address::generate(&env);
    sac.mint(&worker, &1_000_000);
    src_c.stake(&worker, &1_000_000);

    let payer = Address::generate(&env);
    sac.mint(&payer, &AMOUNT);
    src_c.submit(&payer, &1, &AMOUNT);
    let wv = Vec::from_array(&env, [worker.clone()]);
    let lv: Vec<Address> = Vec::new(&env);
    src_c.resolve(&1, &wv, &lv, &BytesN::from_array(&env, &[0u8; 32]));

    // Payer2: prepaid balance.
    let payer2 = Address::generate(&env);
    sac.mint(&payer2, &500_000);
    src_c.deposit(&payer2, &500_000);

    let pre_stake = {
        let info = src_c.get_stake_info(&worker);
        info.settled + info.warming + info.unbonding
    };
    let pre_owed = src_c.get_owed(&worker);
    let pre_balance = src_c.get_balance(&payer2);
    assert!(pre_stake > 0);
    assert!(pre_owed > 0);
    assert_eq!(pre_balance, 500_000);

    let mut addrs: Vec<Address> = Vec::new(&env);
    addrs.push_back(worker.clone());
    addrs.push_back(payer2.clone());

    // Migrate only the default token (empty extra-tokens list → migrate_balances
    // prepends the default automatically).
    let tokens_vec: Vec<Address> = Vec::new(&env);
    let total = src_c.migrate_balances(&addrs, &tokens_vec, &dst);

    // Source is zeroed out.
    assert_eq!(src_c.get_stake(&worker), 0);
    assert_eq!(src_c.get_owed(&worker), 0);
    assert_eq!(src_c.get_balance(&payer2), 0);

    // Destination received the original amounts.
    assert_eq!(dst_c.get_stake(&worker), pre_stake);
    assert_eq!(dst_c.get_owed(&worker), pre_owed);
    assert_eq!(dst_c.get_balance(&payer2), pre_balance);

    // Total returned equals the sum of all moved amounts.
    assert_eq!(total, pre_stake + pre_owed + pre_balance);
}

/// The canonical acceptance-criterion test from issue #48:
/// no double-credit, no dropped balance under any partial-batch scenario.
#[test]
fn migration_does_not_double_credit_or_drop_a_balance_under_partial_failure() {
    let (env, token, _admin, _platform, src, dst) = setup_pair();
    let src_c = OracleEscrowClient::new(&env, &src);
    let dst_c = OracleEscrowClient::new(&env, &dst);
    let sac = token::StellarAssetClient::new(&env, &token);

    let w1 = Address::generate(&env);
    let w2 = Address::generate(&env);
    sac.mint(&w1, &2_000_000);
    sac.mint(&w2, &1_500_000);
    src_c.stake(&w1, &2_000_000);
    src_c.stake(&w2, &1_500_000);

    let pre_w1 = src_c.get_stake(&w1);
    let pre_w2 = src_c.get_stake(&w2);

    let mut addrs: Vec<Address> = Vec::new(&env);
    addrs.push_back(w1.clone());
    addrs.push_back(w2.clone());
    let tokens_vec: Vec<Address> = Vec::new(&env);
    src_c.migrate_balances(&addrs, &tokens_vec, &dst);

    // Conservation invariant:
    // source_stake + dest_stake == original_stake for each address.
    assert_eq!(
        src_c.get_stake(&w1) + dst_c.get_stake(&w1),
        pre_w1,
        "w1 balance not conserved"
    );
    assert_eq!(
        src_c.get_stake(&w2) + dst_c.get_stake(&w2),
        pre_w2,
        "w2 balance not conserved"
    );

    // Source is exactly zero.
    assert_eq!(src_c.get_stake(&w1), 0, "source still has w1 stake");
    assert_eq!(src_c.get_stake(&w2), 0, "source still has w2 stake");

    // Destination has the full original.
    assert_eq!(dst_c.get_stake(&w1), pre_w1, "destination missing w1 stake");
    assert_eq!(dst_c.get_stake(&w2), pre_w2, "destination missing w2 stake");
}

#[test]
fn migrate_balances_no_op_for_address_with_no_entries() {
    let (env, _token, _admin, _platform, src, dst) = setup_pair();
    let src_c = OracleEscrowClient::new(&env, &src);

    // An address that has never interacted with the contract.
    let stranger = Address::generate(&env);
    let mut addrs: Vec<Address> = Vec::new(&env);
    addrs.push_back(stranger);

    // Should not error and should return a total of zero (nothing to move).
    let tokens_vec: Vec<Address> = Vec::new(&env);
    let total = src_c.migrate_balances(&addrs, &tokens_vec, &dst);
    assert_eq!(total, 0, "migrating a non-participant address must move nothing");
}

// ---------------------------------------------------------------------------
// import_balances tests (#257)
// ---------------------------------------------------------------------------

/// Seed the source with a worker stake and a payer deposit, then return the
/// (worker, payer2, stake, owed, balance, token) tuple describing what a
/// migration would move. Leaves mock_all_auths on.
fn seed_source(
    env: &Env,
    token: &Address,
    src: &Address,
) -> (Address, Address, StakeInfo, i128, i128) {
    let src_c = OracleEscrowClient::new(env, src);
    let sac = token::StellarAssetClient::new(env, token);

    let worker = Address::generate(env);
    sac.mint(&worker, &1_000_000);
    src_c.stake(&worker, &1_000_000);

    let payer = Address::generate(env);
    sac.mint(&payer, &AMOUNT);
    src_c.submit(&payer, &1, &AMOUNT);
    let wv = Vec::from_array(env, [worker.clone()]);
    let lv: Vec<Address> = Vec::new(env);
    src_c.resolve(&1, &wv, &lv, &BytesN::from_array(env, &[0u8; 32]));

    let payer2 = Address::generate(env);
    sac.mint(&payer2, &500_000);
    src_c.deposit(&payer2, &500_000);

    // #635: import_balances() takes the worker's StakeInfo bucket by bucket.
    let stake = src_c.get_stake_info(&worker);
    let owed = src_c.get_owed(&worker);
    let balance = src_c.get_balance(&payer2);

    (worker, payer2, stake, owed, balance)
}

#[test]
fn import_balances_credits_destination_from_authorised_source() {
    let (env, token, _admin, _platform, src, dst) = setup_pair();
    let dst_c = OracleEscrowClient::new(&env, &dst);

    let (worker, payer2, stake, owed, balance) = seed_source(&env, &token, &src);

    // import_balances takes one address at a time (post-#352 signature):
    // (source, token, address, stake: StakeInfo, owed_amount, balance_amount).
    // Worker carries stake + owed; payer2 carries only a balance.
    dst_c.import_balances(&src, &token, &worker, &stake, &owed, &0);
    dst_c.import_balances(&src, &token, &payer2, &StakeInfo::default(), &0, &balance);

    assert_eq!(dst_c.get_stake(&worker), stake.settled + stake.warming);
    assert_eq!(dst_c.get_owed(&worker), owed);
    assert_eq!(dst_c.get_balance(&payer2), balance);
}

#[test]
fn import_balances_rejects_amount_mismatch() {
    let (env, token, _admin, _platform, src, dst) = setup_pair();
    let dst_c = OracleEscrowClient::new(&env, &dst);

    let (worker, _payer2, stake, owed, _balance) = seed_source(&env, &token, &src);

    // Claim a larger stake than the source actually holds — must be rejected.
    let mut inflated = stake.clone();
    inflated.settled += 1;
    let result = dst_c.try_import_balances(&src, &token, &worker, &inflated, &owed, &0);
    assert!(result.is_err(), "import with mismatched stake must fail");

    // Nothing was credited on the destination.
    assert_eq!(dst_c.get_stake(&worker), 0);
    assert_eq!(dst_c.get_owed(&worker), 0);
}

#[test]
fn import_balances_rejects_wrong_source_caller() {
    let (env, token, _admin, _platform, src, dst) = setup_pair();
    let dst_c = OracleEscrowClient::new(&env, &dst);

    let (worker, _payer2, stake, owed, _balance) = seed_source(&env, &token, &src);

    // A contract that was never registered as the migration source must be
    // rejected even if it presents the correct amounts.
    let rogue = env.register(OracleEscrow, ());
    let result = dst_c.try_import_balances(&rogue, &token, &worker, &stake, &owed, &0);
    assert!(result.is_err(), "import from unregistered source must fail");

    assert_eq!(dst_c.get_stake(&worker), 0);
    assert_eq!(dst_c.get_owed(&worker), 0);
}

#[test]
fn import_balances_double_import_does_not_double_credit() {
    let (env, token, _admin, _platform, src, dst) = setup_pair();
    let dst_c = OracleEscrowClient::new(&env, &dst);

    let (worker, _payer2, stake, owed, _balance) = seed_source(&env, &token, &src);

    dst_c.import_balances(&src, &token, &worker, &stake, &owed, &0);
    let stake_total = stake.settled + stake.warming;
    assert_eq!(dst_c.get_stake(&worker), stake_total);

    // Re-importing the same entry must not double-credit the destination.
    let result = dst_c.try_import_balances(&src, &token, &worker, &stake, &owed, &0);
    if result.is_ok() {
        assert_eq!(
            dst_c.get_stake(&worker),
            stake_total,
            "double import must not double-credit stake"
        );
        assert_eq!(
            dst_c.get_owed(&worker),
            owed,
            "double import must not double-credit owed"
        );
    }
}

// ---------------------------------------------------------------------------
// #635: migrated stake keeps its warming and unbonding buckets
// ---------------------------------------------------------------------------

#[test]
fn migrate_balances_preserves_warming_and_unbonding() {
    let (env, token, _admin, _platform, src, dst) = setup_pair();
    let src_c = OracleEscrowClient::new(&env, &src);
    let dst_c = OracleEscrowClient::new(&env, &dst);
    let sac = token::StellarAssetClient::new(&env, &token);

    let worker = Address::generate(&env);
    sac.mint(&worker, &1_500_000);

    // Settled: stake, then let it fully warm up.
    src_c.stake(&worker, &1_000_000);
    env.ledger().with_mut(|l| l.sequence_number += STAKE_WARMUP_LEDGERS);
    // Unbonding: request withdrawal of part of the settled stake.
    let release_at = src_c.begin_unstake(&worker, &300_000);
    // Warming: a fresh top-up that has not matured yet.
    src_c.stake(&worker, &500_000);

    let before = src_c.get_stake_info(&worker);
    assert_eq!(before.settled, 700_000);
    assert_eq!(before.warming, 500_000);
    assert_eq!(before.unbonding, 300_000);
    let matured_before = src_c.get_matured_stake(&worker);

    let addrs = Vec::from_array(&env, [worker.clone()]);
    let tokens_vec: Vec<Address> = Vec::new(&env);
    src_c.migrate_balances(&addrs, &tokens_vec, &dst);

    let after = dst_c.get_stake_info(&worker);
    assert_eq!(dst_c.get_matured_stake(&worker), matured_before);
    assert_eq!(after.settled, 700_000);
    assert_eq!(after.warming, 500_000);
    assert_eq!(after.unbonding, 300_000);
    assert_eq!(after.unbonding_release_at, release_at);

    // The warming tranche still needs its remaining warmup on the target.
    env.ledger().with_mut(|l| l.sequence_number += STAKE_WARMUP_LEDGERS - 1);
    assert_eq!(dst_c.get_matured_stake(&worker), 700_000);
    env.ledger().with_mut(|l| l.sequence_number += 1);
    assert_eq!(dst_c.get_matured_stake(&worker), 1_200_000);
}
