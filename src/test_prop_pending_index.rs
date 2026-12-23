#![cfg(test)]

use crate::*;
use proptest::prelude::*;
use soroban_sdk::testutils::Address as _;
use soroban_sdk::testutils::Ledger as _;
use soroban_sdk::{Address, Env, Vec};

const POOL: u64 = 6;

#[derive(Clone, Debug)]
enum Op {
    Submit(u64),
    Resolve(u64),
    Refund(u64),
    RefundTimeout(u64),
    Escalate(u64),
    ResolveChallengeable(u64),
    Finalize(u64),
    AdvanceLedgers(u32),
}

fn op_strategy() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0u64..POOL).prop_map(Op::Submit),
        (0u64..POOL).prop_map(Op::Resolve),
        (0u64..POOL).prop_map(Op::Refund),
        (0u64..POOL).prop_map(Op::RefundTimeout),
        (0u64..POOL).prop_map(Op::Escalate),
        (0u64..POOL).prop_map(Op::ResolveChallengeable),
        (0u64..POOL).prop_map(Op::Finalize),
        (1u32..200).prop_map(Op::AdvanceLedgers),
    ]
}

fn ops_strategy() -> impl Strategy<Value = Vec<Op>> {
    prop::collection::vec(op_strategy(), 1..40).prop_map(|ops| {
        let env = Env::default();
        let mut v = Vec::new(&env);
        for op in ops {
            v.push_back(op);
        }
        v
    })
}

fn setup() -> (Env, Address, Address) {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token = env
        .register_stellar_asset_contract_v2(token_admin.clone())
        .address();
    (env, admin, token)
}

fn is_pending_status(status: &QuestionStatus) -> bool {
    matches!(
        status,
        QuestionStatus::Pending
            | QuestionStatus::Disputed
            | QuestionStatus::ResolvedPending
    )
}

fn expected_pending(env: &Env) -> Vec<u64> {
    let mut out = Vec::new(env);
    for id in 0..POOL {
        if let Some(q) = env
            .storage()
            .persistent()
            .get::<_, Question>(&DataKey::Question(id))
        {
            if is_pending_status(&q.status) {
                out.push_back(id);
            }
        }
    }
    out
}

fn sorted_unique(env: &Env, v: &Vec<u64>) -> Vec<u64> {
    let mut items: std::vec::Vec<u64> = v.iter().collect();
    items.sort_unstable();
    items.dedup();
    let mut out = Vec::new(env);
    for x in items {
        out.push_back(x);
    }
    out
}

fn assert_pending_consistent(env: &Env, contract: &Address) {
    let expected = sorted_unique(env, &expected_pending(env));
    let count = ArbiterContract::pending_count(env.clone(), contract.clone());

    prop_assert_eq!(
        count as usize,
        expected.len() as usize,
        "pending_count mismatch: count={} expected={:?}",
        count,
        expected
    );

    // Collect the union of all pages.
    let mut collected: std::vec::Vec<u64> = std::vec::Vec::new();
    let mut start: u32 = 0;
    loop {
        let page = ArbiterContract::list_pending(env.clone(), contract.clone(), start, 100);
        if page.is_empty() {
            break;
        }
        for id in page.iter() {
            collected.push(id);
        }
        start += 100;
        if start > count + 100 {
            break;
        }
    }
    collected.sort_unstable();
    let before_dedup = collected.len();
    collected.dedup();
    prop_assert_eq!(
        before_dedup,
        collected.len(),
        "list_pending pages contained duplicates: {:?}",
        collected
    );

    let expected_vec: std::vec::Vec<u64> = expected.iter().collect();
    prop_assert_eq!(
        collected,
        expected_vec,
        "list_pending union mismatch"
    );

    // list_pending(count, 100) must be empty.
    let tail = ArbiterContract::list_pending(env.clone(), contract.clone(), count, 100);
    prop_assert!(
        tail.is_empty(),
        "list_pending(count, 100) should be empty but got {:?}",
        tail
    );
}

fn apply_op(env: &Env, contract: &Address, admin: &Address, token: &Address, op: &Op) {
    match op {
        Op::Submit(id) => {
            let _ = ArbiterContract::submit(
                env.clone(),
                contract.clone(),
                admin.clone(),
                *id,
                token.clone(),
                100,
            );
        }
        Op::Resolve(id) => {
            let _ = ArbiterContract::resolve(
                env.clone(),
                contract.clone(),
                admin.clone(),
                *id,
                true,
            );
        }
        Op::Refund(id) => {
            let _ = ArbiterContract::refund(env.clone(), contract.clone(), admin.clone(), *id);
        }
        Op::RefundTimeout(id) => {
            let _ = ArbiterContract::refund_timeout(
                env.clone(),
                contract.clone(),
                admin.clone(),
                *id,
            );
        }
        Op::Escalate(id) => {
            let _ = ArbiterContract::escalate(env.clone(), contract.clone(), admin.clone(), *id);
        }
        Op::ResolveChallengeable(id) => {
            let _ = ArbiterContract::resolve_challengeable(
                env.clone(),
                contract.clone(),
                admin.clone(),
                *id,
                true,
            );
        }
        Op::Finalize(id) => {
            let _ = ArbiterContract::finalize(env.clone(), contract.clone(), admin.clone(), *id);
        }
        Op::AdvanceLedgers(n) => {
            env.ledger().with_mut(|l| {
                l.sequence_number += *n;
            });
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn pending_index_stays_consistent(ops in ops_strategy()) {
        let (env, admin, token) = setup();
        let contract = env.register(ArbiterContract, ());
        // Initialize if the contract exposes an init entrypoint.
        let _ = ArbiterContract::initialize(
            env.clone(),
            contract.clone(),
            admin.clone(),
            token.clone(),
        );

        for op in ops.iter() {
            apply_op(&env, &contract, &admin, &token, &op);
            assert_pending_consistent(&env, &contract);
        }
    }
}