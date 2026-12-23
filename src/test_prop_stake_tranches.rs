#![cfg(test)]

use crate::*;
use proptest::prelude::*;
use soroban_sdk::testutils::Ledger;
use soroban_sdk::{Address, Env, Vec};

/// Operations that the property test can apply to the contract.
#[derive(Clone, Debug)]
enum Op {
    Stake(i128),
    BeginUnstake(i128),
    CompleteUnstake,
    AdvanceLedgers(u32),
    Slash(i128),
}

fn op_strategy() -> impl Strategy<Value = Op> {
    prop_oneof![
        (1i128..=10_000i128).prop_map(Op::Stake),
        (1i128..=10_000i128).prop_map(Op::BeginUnstake),
        Just(Op::CompleteUnstake),
        (1u32..=200u32).prop_map(Op::AdvanceLedgers),
        (1i128..=10_000i128).prop_map(Op::Slash),
    ]
}

fn ops_strategy() -> impl Strategy<Value = Vec<Op>> {
    prop::collection::vec(op_strategy(), 1..=12)
}

struct Harness {
    env: Env,
    client: ContractClient<'static>,
    worker: Address,
    staker: Address,
    resolver: Address,
    total_staked: i128,
    total_paid_out: i128,
    total_slashed: i128,
}

impl Harness {
    fn new() -> Self {
        let env = Env::default();
        env.mock_all_auths();

        let contract_id = env.register_contract(None, Contract);
        let client = ContractClient::new(&env, &contract_id);

        let worker = Address::generate(&env);
        let staker = Address::generate(&env);
        let resolver = Address::generate(&env);

        // Initialize the contract with the worker registered.
        client.initialize(&worker, &resolver);

        Self {
            env,
            client,
            worker,
            staker,
            resolver,
            total_staked: 0,
            total_paid_out: 0,
            total_slashed: 0,
        }
    }

    fn now(&self) -> u32 {
        self.env.ledger().sequence()
    }

    fn assert_invariants(&self) {
        let info = self.client.get_stake_info(&self.worker);

        // 1. warming == sum of tranches
        let tranche_sum: i128 = info.warming_tranches.iter().map(|t| t.amount).sum();
        assert_eq!(
            info.warming, tranche_sum,
            "warming cache must equal sum of warming tranches"
        );

        // 2. tranches are ordered oldest first
        let mut prev_since: Option<u32> = None;
        for t in info.warming_tranches.iter() {
            if let Some(prev) = prev_since {
                assert!(
                    t.since >= prev,
                    "warming tranches must be ordered oldest first"
                );
            }
            prev_since = Some(t.since);
        }

        // 3. no tranche has matured (since + STAKE_WARMUP_LEDGERS <= now)
        //    after a mutating call; matured ones should have been folded into settled.
        let now = self.now();
        for t in info.warming_tranches.iter() {
            assert!(
                t.since + STAKE_WARMUP_LEDGERS > now,
                "matured tranche should have been folded into settled"
            );
        }

        // 4. conservation: settled + warming + unbonding + paid out + slashed == staked
        let accounted = info.settled
            + info.warming
            + info.unbonding
            + self.total_paid_out
            + self.total_slashed;
        assert_eq!(
            accounted, self.total_staked,
            "total stake must be conserved across settled/warming/unbonding/paid/slashed"
        );
    }

    fn apply(&mut self, op: &Op) {
        match op {
            Op::Stake(amount) => {
                // Only stake if the worker is not already staked in a way that
                // would conflict; the contract's stake() is additive.
                if self.client.try_stake(&self.worker, amount).is_ok() {
                    self.total_staked += amount;
                }
            }
            Op::BeginUnstake(amount) => {
                if self.client.try_begin_unstake(&self.worker, amount).is_ok() {
                    // Moving from settled/warming to unbonding does not change
                    // the total staked; no bookkeeping change needed here.
                }
            }
            Op::CompleteUnstake => {
                let info = self.client.get_stake_info(&self.worker);
                let unbonding = info.unbonding;
                if self.client.try_complete_unstake(&self.worker).is_ok() {
                    self.total_paid_out += unbonding;
                }
            }
            Op::AdvanceLedgers(n) => {
                let seq = self.env.ledger().sequence();
                self.env.ledger().set_sequence_number(seq + n);
            }
            Op::Slash(amount) => {
                // Slash via resolve with the worker as loser.
                let info = self.client.get_stake_info(&self.worker);
                let slashable = info.settled + info.warming + info.unbonding;
                let actual = amount.min(slashable);
                if actual > 0 {
                    if self
                        .client
                        .try_resolve(&self.worker, &self.resolver, &actual)
                        .is_ok()
                    {
                        self.total_slashed += actual;
                    }
                }
            }
        }

        // After every mutating call, verify the invariants.
        self.assert_invariants();
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn prop_stake_tranche_invariants(ops in ops_strategy()) {
        // NOTE: This property does not attempt to address the drafted
        // unbounded-tranches issue; a long sequence of small stakes could
        // grow `warming_tranches` without bound. We keep sequences short
        // (<= 12 ops) so the test stays focused on bookkeeping invariants.
        let mut harness = Harness::new();

        // Seed with an initial stake so there is something to work with.
        harness.apply(&Op::Stake(1_000));

        for op in ops.iter() {
            harness.apply(op);
        }
    }
}