#![cfg(test)]

//! Regression tests for #644 (preview_resolve per-loser split), #646
//! (charge emits PrepaidBalanceChanged), #647 (complete_unstake emits
//! UnstakeCompleted) and #649 (single storage write per withdrawal).

use super::*;
use crate::test::{client, contract_events, event_name, fund_worker, setup, token_client, AMOUNT};
use soroban_sdk::{testutils::{Address as _, Ledger}, Address, Map, Symbol, Val, Vec};

fn events_named(f: &crate::test::Fixture, name: &str) -> std::vec::Vec<(Vec<Val>, Val)> {
    contract_events(f)
        .into_iter()
        .filter(|(topics, _)| event_name(f, topics) == Symbol::new(&f.env, name))
        .collect()
}

fn field(f: &crate::test::Fixture, data: &Val, key: &str) -> i128 {
    let m: Map<Symbol, Val> = data.into_val(&f.env);
    m.get(Symbol::new(&f.env, key)).unwrap().into_val(&f.env)
}

/// Builds `winners` + losers with the given stakes, then checks that
/// preview_resolve() matches what resolve() actually credits and pays.
fn assert_preview_matches_resolve(winners: u32, loser_stakes: &[i128]) {
    let f = setup();
    let c = client(&f);
    c.submit(&f.payer, &1, &AMOUNT);

    let mut workers = Vec::new(&f.env);
    for _ in 0..winners {
        workers.push_back(Address::generate(&f.env));
    }
    let mut losers = Vec::new(&f.env);
    for stake in loser_stakes {
        let l = Address::generate(&f.env);
        fund_worker(&f, &l, *stake);
        c.stake(&l, stake);
        losers.push_back(l);
    }

    let platform_before = token_client(&f).balance(&f.platform);
    let preview = c.preview_resolve(&1, &workers, &losers);
    c.resolve(&1, &workers, &losers, &BytesN::from_array(&f.env, &[0u8; 32]));

    for w in workers.iter() {
        assert_eq!(c.get_owed(&w), preview.share_per_worker);
    }
    assert_eq!(
        token_client(&f).balance(&f.platform) - platform_before,
        preview.platform_take
    );
}

#[test]
fn preview_resolve_matches_resolve_with_several_small_losers() {
    // The case from #644: 3 workers, 2 losers each staking 100.
    assert_preview_matches_resolve(3, &[100, 100]);
}

#[test]
fn preview_resolve_matches_resolve_over_pseudo_random_inputs() {
    // Deterministic LCG so the property test is reproducible without
    // pulling in a proptest dependency.
    let mut seed: u64 = 0x644;
    let mut next = |m: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % m
    };
    for _ in 0..24 {
        let winners = 1 + next(5) as u32;
        let loser_count = 1 + next(4) as usize;
        let stakes: std::vec::Vec<i128> =
            (0..loser_count).map(|_| 1 + next(1_000_000) as i128).collect();
        assert_preview_matches_resolve(winners, &stakes);
    }
}

#[test]
fn charge_emits_prepaid_balance_changed_with_negative_amount() {
    let f = setup();
    let c = client(&f);
    c.deposit(&f.payer, &AMOUNT);
    c.charge(&f.payer, &1, &(AMOUNT / 4));

    let evs = events_named(&f, "prepaid_balance_changed");
    assert_eq!(evs.len(), 1);
    let (topics, data) = &evs[0];
    let payer: Address = topics.get(1).unwrap().into_val(&f.env);
    assert_eq!(payer, f.payer);
    assert_eq!(field(&f, data, "amount"), -(AMOUNT / 4));
    assert_eq!(field(&f, data, "new_total"), AMOUNT - AMOUNT / 4);
    assert_eq!(c.get_balance(&f.payer), AMOUNT - AMOUNT / 4);
}

fn unstake_ready(f: &crate::test::Fixture) -> Address {
    let c = client(f);
    let w = Address::generate(&f.env);
    fund_worker(f, &w, 1_000_000);
    c.stake(&w, &400_000);
    let release_at = c.begin_unstake(&w, &150_000);
    f.env.ledger().set_sequence_number(release_at);
    w
}

#[test]
fn complete_unstake_emits_one_unstake_completed() {
    let f = setup();
    let c = client(&f);
    let w = unstake_ready(&f);
    assert_eq!(c.complete_unstake(&w), 150_000);

    let evs = events_named(&f, "unstake_completed");
    assert_eq!(evs.len(), 1);
    let (topics, data) = &evs[0];
    let worker: Address = topics.get(1).unwrap().into_val(&f.env);
    let token: Address = topics.get(2).unwrap().into_val(&f.env);
    assert_eq!(worker, w);
    assert_eq!(token, f.token_address);
    let m: Map<Symbol, Val> = data.into_val(&f.env);
    let amount: i128 = m.get(Symbol::new(&f.env, "amount")).unwrap().into_val(&f.env);
    assert_eq!(amount, 150_000);
}

#[test]
fn claim_unstake_emits_one_unstake_completed() {
    let f = setup();
    let c = client(&f);
    let w = unstake_ready(&f);
    assert_eq!(c.claim_unstake(&w), 150_000);
    assert_eq!(events_named(&f, "unstake_completed").len(), 1);
}

#[test]
fn full_withdraw_balance_removes_the_entry() {
    let f = setup();
    let c = client(&f);
    c.deposit(&f.payer, &AMOUNT);
    c.withdraw_balance(&f.payer, &AMOUNT);
    assert_eq!(c.get_balance(&f.payer), 0);
    let has = f.env.as_contract(&f.contract_id, || {
        f.env
            .storage()
            .persistent()
            .has(&DataKey::Balance(f.payer.clone()))
    });
    assert!(!has, "a zero prepaid balance must be removed, not stored");
}
