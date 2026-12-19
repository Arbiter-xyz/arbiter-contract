use soroban_sdk::{contractimpl, Address, Env, Vec};

use crate::{
    ContractError, OracleEscrow, Question, QuestionStatus, RefundReason,
};

#[contractimpl]
impl OracleEscrow {
    /// Admin-initiated refund for a question.
    ///
    /// Only the contract admin may call this. The question must be in a
    /// refundable state (Pending or Disputed, depending on configuration).
    pub fn refund(env: Env, question_id: u64) -> Result<(), ContractError> {
        Self::require_admin(&env)?;
        Self::do_refund(&env, question_id, false, false)
    }

    /// Admin-initiated refund for a disputed question.
    ///
    /// Allows refunding a question that has escalated to the disputed state.
    pub fn admin_refund_disputed(env: Env, question_id: u64) -> Result<(), ContractError> {
        Self::require_admin(&env)?;
        Self::do_refund(&env, question_id, false, true)
    }

    /// Permissionless refund once the refund timeout has elapsed.
    ///
    /// Any caller may invoke this after the question's refund deadline has
    /// passed, returning the escrowed funds to the payer.
    pub fn refund_timeout(env: Env, question_id: u64) -> Result<(), ContractError> {
        Self::do_refund(&env, question_id, true, false)
    }

    /// Permissionless batch-expiry sweep.
    ///
    /// Attempts a timeout refund for each supplied question id and returns
    /// the per-question result. Failures for individual questions do not
    /// abort the sweep.
    pub fn sweep_timeouts(env: Env, question_ids: Vec<u64>) -> Vec<Result<(), ContractError>> {
        let mut results = Vec::new(&env);
        for question_id in question_ids.iter() {
            results.push_back(Self::try_refund_timeout(&env, question_id));
        }
        results
    }

    /// Reopen a previously refunded question.
    ///
    /// A triggered refund still means "the payer got their money back, full
    /// stop" — `do_refund()`/`refund_timeout()` are unchanged here, funds still
    /// leave the contract. Reopening restores the question to an active state
    /// so it can be answered again, requiring a fresh escrow deposit.
    pub fn reopen_question(env: Env, question_id: u64) -> Result<(), ContractError> {
        Self::require_admin(&env)?;
        let mut question: Question = env
            .storage()
            .persistent()
            .get(&question_id)
            .ok_or(ContractError::QuestionNotFound)?;

        if question.status != QuestionStatus::Refunded {
            return Err(ContractError::InvalidState);
        }

        question.status = QuestionStatus::Pending;
        question.refund_reason = None;
        env.storage().persistent().set(&question_id, &question);

        Ok(())
    }
}

impl OracleEscrow {
    /// Shared refund implementation used by `refund`, `admin_refund_disputed`
    /// and `refund_timeout`.
    ///
    /// When `via_timeout` is true the caller is not required to be the admin,
    /// but the question's refund deadline must have elapsed. When
    /// `allow_escalated` is true a disputed question may also be refunded.
    fn do_refund(
        env: &Env,
        question_id: u64,
        via_timeout: bool,
        allow_escalated: bool,
    ) -> Result<(), ContractError> {
        let mut question: Question = env
            .storage()
            .persistent()
            .get(&question_id)
            .ok_or(ContractError::QuestionNotFound)?;

        if question.status == QuestionStatus::Refunded {
            return Err(ContractError::AlreadyRefunded);
        }

        if via_timeout {
            let now = env.ledger().timestamp();
            if now < question.refund_deadline {
                return Err(ContractError::RefundTimeoutNotReached);
            }
        }

        if question.status == QuestionStatus::Disputed && !allow_escalated && !via_timeout {
            return Err(ContractError::InvalidState);
        }

        let payer = question.payer.clone();
        let amount = question.escrow_amount;

        question.status = QuestionStatus::Refunded;
        question.refund_reason = Some(if via_timeout {
            RefundReason::Timeout
        } else {
            RefundReason::Admin
        });
        env.storage().persistent().set(&question_id, &question);

        if amount > 0 {
            Self::transfer_token(env, &question.token, &payer, amount)?;
        }

        Ok(())
    }

    /// Attempt a timeout refund for a single question, converting any error
    /// into a `Result` value for use by `sweep_timeouts`.
    fn try_refund_timeout(env: &Env, question_id: &u64) -> Result<(), ContractError> {
        Self::do_refund(env, *question_id, true, false)
    }
}