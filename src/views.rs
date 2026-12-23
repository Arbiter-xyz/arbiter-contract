use soroban_sdk::{Address, Env, Vec};

use crate::{
    ContractError, OracleEscrow, Question, QuestionBasket, QuestionToken, TimeoutLedger,
};

#[contractimpl]
impl OracleEscrow {
    pub fn get_question(env: Env, question_id: u64) -> Result<Question, ContractError> {
        Self::load_question(&env, question_id)
    }

    /// Shared internal read: every resolve/escalate/challenge path loads a
    /// question through this helper so the "not found" error is uniform.
    pub(crate) fn load_question(env: &Env, question_id: u64) -> Result<Question, ContractError> {
        env.storage()
            .persistent()
            .get(&crate::DataKey::Question(question_id))
            .ok_or(ContractError::QuestionNotFound)
    }

    pub fn get_questions(env: Env, question_ids: Vec<u64>) -> Result<Vec<Question>, ContractError> {
        let mut out = Vec::new(env);
        for id in question_ids.iter() {
            out.push_back(Self::load_question(&env, id)?);
        }
        Ok(out)
    }

    pub fn get_category_count(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&crate::DataKey::CategoryCount)
            .unwrap_or(0)
    }

    pub fn is_paused(env: Env) -> bool {
        Self::paused(&env)
    }

    /// #110: one-call deployment health view — open question count,
    /// paused flag and pending-resolution count.
    pub fn get_health(env: Env) -> (u32, bool, u32) {
        let open = env
            .storage()
            .instance()
            .get(&crate::DataKey::OpenQuestionCount)
            .unwrap_or(0);
        let paused = Self::paused(&env);
        let pending = Self::pending_count(env.clone());
        (open, paused, pending)
    }

    pub fn get_timeout_ledgers(env: Env) -> Vec<TimeoutLedger> {
        env.storage()
            .instance()
            .get(&crate::DataKey::TimeoutLedgers)
            .unwrap_or_else(|| Vec::new(&env))
    }

    pub fn get_token(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&crate::DataKey::Token)
            .expect("token not set")
    }

    pub fn get_admin(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&crate::DataKey::Admin)
            .expect("admin not set")
    }

    pub fn get_platform(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&crate::DataKey::Platform)
            .expect("platform not set")
    }

    pub fn get_question_token(env: Env, question_id: u64) -> Result<QuestionToken, ContractError> {
        env.storage()
            .persistent()
            .get(&crate::DataKey::QuestionToken(question_id))
            .ok_or(ContractError::QuestionNotFound)
    }

    pub fn get_question_basket(
        env: Env,
        question_id: u64,
    ) -> Result<QuestionBasket, ContractError> {
        env.storage()
            .persistent()
            .get(&crate::DataKey::QuestionBasket(question_id))
            .ok_or(ContractError::QuestionNotFound)
    }

    pub fn pending_count(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&crate::DataKey::PendingCount)
            .unwrap_or(0)
    }

    pub fn list_pending(env: Env) -> Vec<u64> {
        env.storage()
            .instance()
            .get(&crate::DataKey::PendingList)
            .unwrap_or_else(|| Vec::new(&env))
    }

    // ---- Issue #84: dry-run resolve() simulation ----------------------
    //
    // Simplifications vs. the full issue:
    //  - This duplicates resolve()'s validation + arithmetic rather than
    //    refactoring resolve() itself to share a common "compute" path with
    //    it. That keeps the change additive and behavior-neutral for the
    //    live resolve() path.
    //  - Only the outcome and payout amounts are returned; no state is
    //    written and no token transfers are performed.
    pub fn preview_resolve(
        env: Env,
        question_id: u64,
        outcome: u32,
    ) -> Result<(u32, i128, i128), ContractError> {
        let question = Self::load_question(&env, question_id)?;
        if question.resolved {
            return Err(ContractError::AlreadyResolved);
        }
        if outcome > 1 {
            return Err(ContractError::InvalidOutcome);
        }
        let basket = Self::get_question_basket(env.clone(), question_id)?;
        let (yes_payout, no_payout) = Self::preview_slash(env, question_id, outcome)?;
        Ok((outcome, yes_payout, no_payout))
    }

    pub fn preview_slash(
        env: Env,
        question_id: u64,
        outcome: u32,
    ) -> Result<(i128, i128), ContractError> {
        let question = Self::load_question(&env, question_id)?;
        if question.resolved {
            return Err(ContractError::AlreadyResolved);
        }
        if outcome > 1 {
            return Err(ContractError::InvalidOutcome);
        }
        let basket = Self::get_question_basket(env.clone(), question_id)?;
        let total = basket.yes_pool + basket.no_pool;
        let fee = total * Self::platform_fee_bps(&env) as i128 / 10_000;
        let distributable = total - fee;
        if outcome == 1 {
            Ok((distributable, 0))
        } else {
            Ok((0, distributable))
        }
    }
}