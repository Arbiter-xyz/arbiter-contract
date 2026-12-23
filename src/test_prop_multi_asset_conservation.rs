//! Env-backed multi-asset conservation property tests.
//!
//! Unlike `test_property_based.rs` (which is pure arithmetic and never touches
//! the contract), this suite drives the real contract with a live `Env` and two
//! tokens: the default token plus one allowlisted 6-decimal SAC.
//!
//! The core invariant, checked after every step and for every token `T`:
//!
//! ```text
//! T.balance(contract) ==
//!       Σ open question amounts in T
//!     + Σ balances(T)
//!     + Σ stake settled/warming/unbonding(T)
//!     + Σ owed(T)
//! ```
//!
//! We also assert that no participant's view value is ever negative.
//!
//! This is the property that catches the drafted `complete_unstake_asset()`
//! loss (#352): on that build the contract pays out more than it holds for the
//! asset token, so the invariant fails and `proptest` minimizes the sequence
//! down to the offending `stake_asset` / `begin_unstake_asset` /
//! `complete_unstake_asset` triple.

#![cfg(test)]

use proptest::prelude::*;
use soroban_sdk::testutils::Address as _;
use soroban_sdk::testutils::Ledger as _;
use soroban_sdk::{Address, Env, Vec};

use crate::{
    ArbiterContract, ArbiterContractClient, ContractError, QuestionStatus,
};

/// Number of proptest cases. The issue asks for 256 on a fixed build; the
/// scheduled deeper run can raise this via `PROPTEST_CASES`.
const CASES: u32 = 256;

/// A single randomized operation against the contract.
#[derive(Clone, Debug)]
enum Op {
    Submit { amount: i128 },
    SubmitAsset { amount: i128 },
    Deposit { amount: i128 },
    DepositAsset { amount: i128 },
    Charge { amount: i128 },
    ChargeAsset { amount: i128 },
    Stake { amount: i128 },
    StakeAsset { amount: i128 },
    BeginUnstake,
    BeginUnstakeAsset,
    CompleteUnstake,
    CompleteUnstakeAsset,
    Resolve,
    Refund,
    RefundTimeout,
    Withdraw { amount: i128 },
    WithdrawAsset { amount: i128 },
    WithdrawBalance { amount: i128 },
    WithdrawBalanceAsset { amount: i128 },
    AdvanceLedgers { delta: u32 },
}

fn op_strategy() -> impl Strategy<Value = Op> {
    // Amounts are kept small so that a 256-case run stays fast and so that
    // interesting "just barely enough" boundaries are hit often.
    let amount = 1i128..=1_000i128;
    let delta = 1u32..=200u32;

    prop_oneof![
        amount.clone().prop_map(|amount| Op::Submit { amount }),
        amount.clone().prop_map(|amount| Op::SubmitAsset { amount }),
        amount.clone().prop_map(|amount| Op::Deposit { amount }),
        amount.clone().prop_map(|amount| Op::DepositAsset { amount }),
        amount.clone().prop_map(|amount| Op::Charge { amount }),
        amount.clone().prop_map(|amount| Op::ChargeAsset { amount }),
        amount.clone().prop_map(|amount| Op::Stake { amount }),
        amount.clone().prop_map(|amount| Op::StakeAsset { amount }),
        Just(Op::BeginUnstake),
        Just(Op::BeginUnstakeAsset),
        Just(Op::CompleteUnstake),
        Just(Op::CompleteUnstakeAsset),
        Just(Op::Resolve),
        Just(Op::Refund),
        Just(Op::RefundTimeout),
        amount.clone().prop_map(|amount| Op::Withdraw { amount }),
        amount.clone().prop_map(|amount| Op::WithdrawAsset { amount }),
        amount.clone().prop_map(|amount| Op::WithdrawBalance { amount }),
        amount.clone().prop_map(|amount| Op::WithdrawBalanceAsset { amount }),
        delta.prop_map(|delta| Op::AdvanceLedgers { delta }),
    ]
}

fn ops_strategy() -> impl Strategy<Value = Vec<Op>> {
    prop::collection::vec(op_strategy(), 1..=24)
}

/// A live contract plus the two tokens and the actors used by the property.
struct Harness {
    env: Env,
    client: ArbiterContractClient<'static>,
    contract: Address,
    default_token: Address,
    asset_token: Address,
    admin: Address,
    worker: Address,
    poster: Address,
    staker: Address,
    question_id: u32,
}

impl Harness {
    fn new() -> Self {
        let env = Env::default();
        env.mock_all_auths();

        let contract = env.register(ArbiterContract, ());
        let client = ArbiterContractClient::new(&env, &contract);

        let admin = Address::generate(&env);
        let worker = Address::generate(&env);
        let poster = Address::generate(&env);
        let staker = Address::generate(&env);

        // Default token (7 decimals) and one allowlisted 6-decimal SAC.
        let default_token = env
            .register_stellar_asset_contract_v2(admin.clone())
            .address();
        let asset_token = env
            .register_stellar_asset_contract_v2(admin.clone())
            .address();

        client.initialize(&admin, &default_token);
        client.allow_token(&admin, &asset_token);

        // Fund the actors generously so that failures come from the contract's
        // accounting, not from an actor running out of tokens.
        for token in [&default_token, &asset_token] {
            for actor in [&admin, &worker, &poster, &staker] {
                soroban_sdk::token::StellarAssetClient::new(&env, token)
                    .mint(actor, &1_000_000_000i128);
            }
        }

        // Seed a single open question that the operations act upon.
        let question_id = client.submit(
            &poster,
            &worker,
            &1_000i128,
            &soroban_sdk::String::from_str(&env, "q"),
            &soroban_sdk::String::from_str(&env, "a"),
            &100u32,
        );

        Self {
            env,
            client,
            contract,
            default_token,
            asset_token,
            admin,
            worker,
            poster,
            staker,
            question_id,
        }
    }

    fn token_balance(&self, token: &Address) -> i128 {
        soroban_sdk::token::TokenClient::new(&self.env, token).balance(&self.contract)
    }

    /// Apply one operation. Errors are expected and ignored: the property is
    /// about conservation, not about which operations succeed.
    fn apply(&mut self, op: &Op) {
        let qid = self.question_id;
        let _ = match op {
            Op::Submit { amount } => self.client.try_submit(
                &self.poster,
                &self.worker,
                amount,
                &soroban_sdk::String::from_str(&self.env, "q"),
                &soroban_sdk::String::from_str(&self.env, "a"),
                &100u32,
            ),
            Op::SubmitAsset { amount } => self.client.try_submit_asset(
                &self.poster,
                &self.worker,
                &self.asset_token,
                amount,
                &soroban_sdk::String::from_str(&self.env, "q"),
                &soroban_sdk::String::from_str(&self.env, "a"),
                &100u32,
            ),
            Op::Deposit { amount } => self.client.try_deposit(&self.poster, &qid, amount),
            Op::DepositAsset { amount } => {
                self.client.try_deposit_asset(&self.poster, &qid, &self.asset_token, amount)
            }
            Op::Charge { amount } => self.client.try_charge(&self.worker, &qid, amount),
            Op::ChargeAsset { amount } => {
                self.client.try_charge_asset(&self.worker, &qid, &self.asset_token, amount)
            }
            Op::Stake { amount } => self.client.try_stake(&self.staker, &qid, amount),
            Op::StakeAsset { amount } => {
                self.client.try_stake_asset(&self.staker, &qid, &self.asset_token, amount)
            }
            Op::BeginUnstake => self.client.try_begin_unstake(&self.staker, &qid),
            Op::BeginUnstakeAsset => {
                self.client.try_begin_unstake_asset(&self.staker, &qid, &self.asset_token)
            }
            Op::CompleteUnstake => self.client.try_complete_unstake(&self.staker, &qid),
            Op::CompleteUnstakeAsset => {
                self.client.try_complete_unstake_asset(&self.staker, &qid, &self.asset_token)
            }
            Op::Resolve => self.client.try_resolve(&self.admin, &qid),
            Op::Refund => self.client.try_refund(&self.poster, &qid),
            Op::RefundTimeout => self.client.try_refund_timeout(&self.poster, &qid),
            Op::Withdraw { amount } => self.client.try_withdraw(&self.worker, &qid, amount),
            Op::WithdrawAsset { amount } => {
                self.client.try_withdraw_asset(&self.worker, &qid, &self.asset_token, amount)
            }
            Op::WithdrawBalance { amount } => {
                self.client.try_withdraw_balance(&self.worker, &self.default_token, amount)
            }
            Op::WithdrawBalanceAsset { amount } => {
                self.client.try_withdraw_balance(&self.worker, &self.asset_token, amount)
            }
            Op::AdvanceLedgers { delta } => {
                self.env.ledger().with_mut(|l| {
                    l.sequence_number += *delta;
                });
                Ok(())
            }
        };
    }

    /// Sum of everything the contract owes in `token`, computed from the
    /// contract's own views.
    fn owed(&self, token: &Address) -> i128 {
        let mut total: i128 = 0;

        // Open question amounts in `token`.
        let questions = self.client.get_questions();
        for q in questions.iter() {
            if q.token == *token {
                total += q.amount;
            }
        }

        // Per-participant balances in `token`.
        for actor in [&self.admin, &self.worker, &self.poster, &self.staker] {
            total += self.client.get_balance(actor, token);
        }

        // Stake settled / warming / unbonding in `token`.
        for actor in [&self.admin, &self.worker, &self.poster, &self.staker] {
            let stake = self.client.get_stake(actor, token);
            total += stake.settled + stake.warming + stake.unbonding;
        }

        // Owed amounts in `token` (e.g. pending withdrawals).
        total += self.client.get_owed(token);

        total
    }

    /// Assert the conservation invariant for both tokens, plus the
    /// non-negativity of every participant's view value.
    fn assert_conserved(&self, step: usize, op: &Op) {
        for token in [&self.default_token, &self.asset_token] {
            let held = self.token_balance(token);
            let owed = self.owed(token);
            assert_eq!(
                held, owed,
                "token conservation violated at step {step} after {op:?}: \
                 contract holds {held} but owes {owed}"
            );
        }

        for actor in [&self.admin, &self.worker, &self.poster, &self.staker] {
            for token in [&self.default_token, &self.asset_token] {
                let balance = self.client.get_balance(actor, token);
                assert!(
                    balance >= 0,
                    "negative balance view for {actor:?} in {token:?} at step {step} \
                     after {op:?}: {balance}"
                );

                let stake = self.client.get_stake(actor, token);
                assert!(
                    stake.settled >= 0 && stake.warming >= 0 && stake.unbonding >= 0,
                    "negative stake view for {actor:?} in {token:?} at step {step} \
                     after {op:?}: {stake:?}"
                );
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: CASES,
        .. ProptestConfig::default()
    })]

    /// Per-token escrow conservation across a random operation sequence.
    ///
    /// On the fixed build this passes. On 7587672 + build fix it reproduces
    /// the drafted `complete_unstake_asset()` loss: the minimized case is
    /// `[StakeAsset { .. }, BeginUnstakeAsset, CompleteUnstakeAsset]`, after
    /// which the contract's asset-token balance is below what it owes.
    #[test]
    fn multi_asset_conservation(ops in ops_strategy()) {
        let mut h = Harness::new();

        // The seeded question must itself be conserved before we start.
        h.assert_conserved(0, &Op::AdvanceLedgers { delta: 0 });

        for (i, op) in ops.iter().enumerate() {
            h.apply(&op);
            h.assert_conserved(i + 1, &op);
        }
    }
}