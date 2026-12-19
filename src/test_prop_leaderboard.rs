//! Property tests for the on-chain leaderboard (issue #699).
//!
//! `update_leaderboard()` maintains a capped, sorted list by insertion and
//! eviction. These tests assert the invariant that the leaderboard is always
//! the top `LEADERBOARD_CAP` of `get_resolved_count()` across all workers.

extern crate std;

use crate::*;
use proptest::prelude::*;
use soroban_sdk::testutils::Address as _;
use soroban_sdk::{Address, Env, Vec};
use std::collections::BTreeMap;

/// One resolve() call: a subset of workers (indices into the worker list)
/// that get credited, and the amount each is credited.
#[derive(Debug, Clone)]
struct ResolveStep {
    /// Indices of workers credited in this step.
    workers: std::vec::Vec<usize>,
    /// Amount credited to each worker in `workers` (same length).
    amounts: std::vec::Vec<u32>,
}

fn resolve_step_strategy(num_workers: usize) -> impl Strategy<Value = ResolveStep> {
    // Pick a non-empty subset of worker indices, then an amount per index.
    prop::collection::vec(
        (0usize..num_workers, 1u32..=50u32),
        1..=num_workers,
    )
    .prop_map(|pairs| {
        // Deduplicate indices, keeping the first amount seen for each.
        let mut seen: BTreeMap<usize, u32> = BTreeMap::new();
        for (idx, amt) in pairs {
            seen.entry(idx).or_insert(amt);
        }
        let mut workers = std::vec::Vec::new();
        let mut amounts = std::vec::Vec::new();
        for (idx, amt) in seen {
            workers.push(idx);
            amounts.push(amt);
        }
        ResolveStep { workers, amounts }
    })
}

fn scenario_strategy() -> impl Strategy<Value = (usize, std::vec::Vec<ResolveStep>)> {
    (1usize..=60usize).prop_flat_map(|num_workers| {
        (
            Just(num_workers),
            prop::collection::vec(resolve_step_strategy(num_workers), 1..=8),
        )
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn leaderboard_is_top_n_of_resolved_counts(
        (num_workers, steps) in scenario_strategy()
    ) {
        let env = Env::default();
        env.mock_all_auths();

        let contract_id = env.register(ArbiterContract, ());
        let client = ArbiterContractClient::new(&env, &contract_id);

        // Create the workers.
        let mut workers: Vec<Address> = Vec::new(&env);
        for _ in 0..num_workers {
            workers.push_back(Address::generate(&env));
        }

        // Track expected resolved counts off-chain for cross-checking.
        let mut expected: BTreeMap<Address, u32> = BTreeMap::new();
        for w in workers.iter() {
            expected.insert(w.clone(), 0);
        }

        for step in steps.iter() {
            // Build the credited worker list and amounts for this resolve().
            let mut credited: Vec<Address> = Vec::new(&env);
            let mut amounts: Vec<u32> = Vec::new(&env);
            for (i, &idx) in step.workers.iter().enumerate() {
                let addr = workers.get(idx as u32).unwrap();
                credited.push_back(addr.clone());
                amounts.push_back(step.amounts[i]);
                *expected.get_mut(&addr).unwrap() += step.amounts[i];
            }

            // Call resolve() crediting this subset. The exact signature of
            // resolve() may vary; we invoke the helper that credits workers.
            client.resolve(&credited, &amounts);

            // --- Invariant checks after each resolve ---

            let leaderboard = client.get_leaderboard();

            // 1. Length is capped.
            prop_assert!(
                leaderboard.len() <= LEADERBOARD_CAP,
                "leaderboard length {} exceeds cap {}",
                leaderboard.len(),
                LEADERBOARD_CAP
            );

            // 2. Sorted descending by count, no duplicate addresses, and each
            //    listed count equals get_resolved_count(addr).
            let mut listed: BTreeMap<Address, u32> = BTreeMap::new();
            let mut prev_count: Option<u32> = None;
            for entry in leaderboard.iter() {
                let addr = entry.worker.clone();
                let count = entry.count;

                prop_assert!(
                    !listed.contains_key(&addr),
                    "duplicate address in leaderboard"
                );
                listed.insert(addr.clone(), count);

                if let Some(prev) = prev_count {
                    prop_assert!(
                        prev >= count,
                        "leaderboard not sorted descending: {} followed by {}",
                        prev,
                        count
                    );
                }
                prev_count = Some(count);

                let actual = client.get_resolved_count(&addr);
                prop_assert_eq!(
                    count,
                    actual,
                    "leaderboard count does not match get_resolved_count"
                );
                prop_assert_eq!(
                    count,
                    *expected.get(&addr).unwrap(),
                    "leaderboard count does not match expected off-chain count"
                );
            }

            // 3. Minimum listed count >= count of every unlisted worker
            //    (ties allowed).
            let min_listed = leaderboard
                .iter()
                .map(|e| e.count)
                .min();

            for w in workers.iter() {
                if !listed.contains_key(&w) {
                    let w_count = client.get_resolved_count(&w);
                    if let Some(min_c) = min_listed {
                        prop_assert!(
                            min_c >= w_count,
                            "unlisted worker count {} exceeds min listed count {}",
                            w_count,
                            min_c
                        );
                    } else {
                        // Leaderboard empty: unlisted worker must have count 0.
                        prop_assert_eq!(
                            w_count,
                            0,
                            "leaderboard empty but unlisted worker has nonzero count"
                        );
                    }
                }
            }
        }
    }
}