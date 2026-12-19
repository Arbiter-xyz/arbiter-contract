//! Question lifecycle entry points and pending-question index maintenance.
//!
//! This module holds the question submission variants, the question opening /
//! recording helpers, the pending index bookkeeping and the `touch*` helpers.
//! All items were moved verbatim from `lib.rs`.

use soroban_sdk::{Address, Env, Vec};

use crate::{
    ContractError, DataKey, OracleEscrow, Question, QuestionStatus, Schema, MAX_QUESTIONS_PER_ACCOUNT,
};

#[soroban_sdk::contractimpl]
impl OracleEscrow {
    /// Submit an answer to a question, escrowing `amount` from `payer`.
    pub fn submit(
        env: Env,
        payer: Address,
        question_id: u64,
        amount: i128,
    ) -> Result<(), ContractError> {
        Self::submit_core(&env, payer, question_id, amount, None, None)
    }

    /// Submit an answer to a question with an explicit schema hash.
    pub fn submit_with_schema_hash(
        env: Env,
        payer: Address,
        question_id: u64,
        amount: i128,
        schema_hash: soroban_sdk::BytesN<32>,
    ) -> Result<(), ContractError> {
        Self::submit_core(&env, payer, question_id, amount, Some(schema_hash), None)
    }

    /// Submit an answer to a question with an explicit category.
    pub fn submit_with_category(
        env: Env,
        payer: Address,
        question_id: u64,
        amount: i128,
        category: u32,
    ) -> Result<(), ContractError> {
        Self::submit_core(&env, payer, question_id, amount, None, Some(category))
    }

    /// Submit an answer to a question paid in an asset token.
    pub fn submit_asset(
        env: Env,
        payer: Address,
        question_id: u64,
        amount: i128,
        asset: Address,
    ) -> Result<(), ContractError> {
        payer.require_auth();

        let question = Self::get_question_or_err(&env, question_id)?;
        if question.status != QuestionStatus::Open {
            return Err(ContractError::QuestionNotOpen);
        }
        if amount <= 0 {
            return Err(ContractError::InvalidAmount);
        }

        let token_client = soroban_sdk::token::Client::new(&env, &asset);
        token_client.transfer(&payer, &env.current_contract_address(), &amount);

        Self::record_question(&env, payer, question_id, amount, Some(asset))?;
        Ok(())
    }

    /// Shared implementation for the `submit*` entry points.
    pub(crate) fn submit_core(
        env: &Env,
        payer: Address,
        question_id: u64,
        amount: i128,
        schema_hash: Option<soroban_sdk::BytesN<32>>,
        category: Option<u32>,
    ) -> Result<(), ContractError> {
        payer.require_auth();

        let question = Self::get_question_or_err(env, question_id)?;
        if question.status != QuestionStatus::Open {
            return Err(ContractError::QuestionNotOpen);
        }
        if amount <= 0 {
            return Err(ContractError::InvalidAmount);
        }

        if let Some(hash) = schema_hash {
            let schema = Schema {
                hash,
                question_id,
            };
            env.storage()
                .persistent()
                .set(&DataKey::Schema(question_id), &schema);
        }

        if let Some(cat) = category {
            env.storage()
                .persistent()
                .set(&DataKey::Category(question_id), &cat);
        }

        let balance_key = DataKey::Balance(payer.clone());
        let balance: i128 = env.storage().persistent().get(&balance_key).unwrap_or(0);
        env.storage()
            .persistent()
            .set(&balance_key, &(balance + amount));

        Self::record_question(env, payer, question_id, amount, None)?;
        Ok(())
    }

    /// Open a question for submissions.
    pub fn open_question(
        env: Env,
        payer: Address,
        question_id: u64,
        amount: i128,
    ) -> Result<(), ContractError> {
        payer.require_auth();

        if amount <= 0 {
            return Err(ContractError::InvalidAmount);
        }

        let key = DataKey::Question(question_id);
        if env.storage().persistent().has(&key) {
            return Err(ContractError::QuestionAlreadyExists);
        }

        let question = Question {
            id: question_id,
            payer: payer.clone(),
            amount,
            status: QuestionStatus::Open,
        };
        Self::store_question(&env, question_id, &question);

        let balance_key = DataKey::Balance(payer.clone());
        let balance: i128 = env.storage().persistent().get(&balance_key).unwrap_or(0);
        env.storage()
            .persistent()
            .set(&balance_key, &(balance + amount));

        Self::index_add(&env, &payer, question_id)?;
        Ok(())
    }

    /// Record a submission against an existing question.
    pub(crate) fn record_question(
        env: &Env,
        payer: Address,
        question_id: u64,
        amount: i128,
        asset: Option<Address>,
    ) -> Result<(), ContractError> {
        let stake_key = DataKey::Stake(payer.clone());
        let stake: i128 = env.storage().persistent().get(&stake_key).unwrap_or(0);
        env.storage()
            .persistent()
            .set(&stake_key, &(stake + amount));

        if let Some(asset_addr) = asset {
            env.storage()
                .persistent()
                .set(&DataKey::Asset(question_id), &asset_addr);
        }

        Self::index_add(env, &payer, question_id)?;
        Ok(())
    }

    /// Persist a question and extend its TTL.
    pub(crate) fn store_question(env: &Env, question_id: u64, question: &Question) {
        let key = DataKey::Question(question_id);
        env.storage().persistent().set(&key, question);
        Self::extend_question_ttl(env, &key, question);
    }

    /// Settle a question, marking it closed and releasing its index entry.
    pub(crate) fn settle_question(
        env: &Env,
        question_id: u64,
        status: QuestionStatus,
    ) -> Result<(), ContractError> {
        let mut question = Self::get_question_or_err(env, question_id)?;
        question.status = status;
        Self::store_question(env, question_id, &question);
        Self::index_remove(env, &question.payer, question_id)?;
        Ok(())
    }

    /// Add `question_id` to the pending index for `account`.
    pub(crate) fn index_add(
        env: &Env,
        account: &Address,
        question_id: u64,
    ) -> Result<(), ContractError> {
        let key = DataKey::Pending(account.clone());
        let mut pending: Vec<u64> = env.storage().persistent().get(&key).unwrap_or(Vec::new(env));

        if pending.contains(question_id) {
            return Ok(());
        }
        if pending.len() >= MAX_QUESTIONS_PER_ACCOUNT {
            return Err(ContractError::TooManyQuestions);
        }

        pending.push_back(question_id);
        env.storage().persistent().set(&key, &pending);
        Ok(())
    }

    /// Remove `question_id` from the pending index for `account`.
    pub(crate) fn index_remove(
        env: &Env,
        account: &Address,
        question_id: u64,
    ) -> Result<(), ContractError> {
        let key = DataKey::Pending(account.clone());
        let pending: Vec<u64> = match env.storage().persistent().get(&key) {
            Some(p) => p,
            None => return Ok(()),
        };

        let mut updated: Vec<u64> = Vec::new(env);
        for id in pending.iter() {
            if id != question_id {
                updated.push_back(id);
            }
        }

        env.storage().persistent().set(&key, &updated);
        Ok(())
    }

    /// Extend the TTL of every storage entry associated with `account`.
    pub fn touch(env: Env, account: Address) -> Result<(), ContractError> {
        for key in [
            DataKey::Owed(account.clone()),
            DataKey::Stake(account.clone()),
            DataKey::Balance(account.clone()),
            DataKey::Pending(account.clone()),
        ] {
            Self::extend_key_ttl(&env, &key);
        }
        Ok(())
    }

    /// Extend the TTL of the asset entry associated with `account`.
    pub fn touch_asset(env: Env, account: Address) -> Result<(), ContractError> {
        Self::extend_key_ttl(&env, &DataKey::Asset(account));
        Ok(())
    }

    /// Extend the TTL of the question entry for `question_id`.
    pub fn touch_question(env: Env, question_id: u64) -> Result<(), ContractError> {
        let key = DataKey::Question(question_id);
        let question = Self::get_question_or_err(&env, question_id)?;
        Self::extend_question_ttl(&env, &key, &question);
        Ok(())
    }
}