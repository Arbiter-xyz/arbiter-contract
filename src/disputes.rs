#![allow(unused_imports)]
use soroban_sdk::{contractimpl, Address, BytesN, Env, String, Symbol, Vec};

use crate::{
    ContractError, DataKey, EscalatedQuestion, OracleEscrow, PendingResolution, Question,
    Resolution, ResolutionOutcome, ResolutionStatus,
};

// -----------------------------------------------------------------------
// #49 Second-tier dispute quorum
// -----------------------------------------------------------------------
//
// Design decision: the escalate() entry point is admin-gated, mirroring
// the admin-gated resolution flow. A question that has been resolved can
// be escalated to a second-tier quorum when the first-tier outcome is
// contested. The escalated question records the original resolution and
// the escalation reason so that the second-tier quorum can review it.
//
// The second-tier quorum is configured on the contract and is expected to
// be a larger, more trusted set of voters than the first-tier quorum. Once
// the second-tier quorum reaches consensus, `escalate_resolve` writes the
// final outcome and clears the pending escalation state.

#[contractimpl]
impl OracleEscrow {
    /// Escalate a resolved question to the second-tier dispute quorum.
    ///
    /// Admin-gated. The question must already have a resolution recorded and
    /// must not already be escalated. Records an `EscalatedQuestion` entry
    /// capturing the original outcome and the escalation reason.
    pub fn escalate(
        env: Env,
        admin: Address,
        question_id: u64,
        reason: String,
    ) -> Result<(), ContractError> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::NotInitialized)?;
        if admin != stored_admin {
            return Err(ContractError::Unauthorized);
        }

        let question: Question = env
            .storage()
            .persistent()
            .get(&DataKey::Question(question_id))
            .ok_or(ContractError::QuestionNotFound)?;

        let resolution: Resolution = env
            .storage()
            .persistent()
            .get(&DataKey::Resolution(question_id))
            .ok_or(ContractError::NotResolved)?;

        if env
            .storage()
            .persistent()
            .has(&DataKey::EscalatedQuestion(question_id))
        {
            return Err(ContractError::AlreadyEscalated);
        }

        let escalated = EscalatedQuestion {
            question_id,
            original_outcome: resolution.outcome,
            reason,
            escalated_at: env.ledger().timestamp(),
            resolved: false,
        };

        env.storage()
            .persistent()
            .set(&DataKey::EscalatedQuestion(question_id), &escalated);

        env.events().publish(
            (Symbol::new(&env, "escalated"), question_id),
            (question.id, escalated.escalated_at),
        );

        Ok(())
    }

    /// Resolve an escalated question with the second-tier quorum outcome.
    ///
    /// Admin-gated. Writes the final outcome to the question's resolution and
    /// marks the escalation as resolved. The pending resolution (if any) is
    /// cleared so that the question is considered final.
    pub fn escalate_resolve(
        env: Env,
        admin: Address,
        question_id: u64,
        outcome: ResolutionOutcome,
    ) -> Result<(), ContractError> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::NotInitialized)?;
        if admin != stored_admin {
            return Err(ContractError::Unauthorized);
        }

        let mut escalated: EscalatedQuestion = env
            .storage()
            .persistent()
            .get(&DataKey::EscalatedQuestion(question_id))
            .ok_or(ContractError::NotEscalated)?;

        if escalated.resolved {
            return Err(ContractError::AlreadyResolved);
        }

        let mut resolution: Resolution = env
            .storage()
            .persistent()
            .get(&DataKey::Resolution(question_id))
            .ok_or(ContractError::NotResolved)?;

        resolution.outcome = outcome;
        resolution.status = ResolutionStatus::Finalized;
        resolution.resolved_at = env.ledger().timestamp();

        env.storage()
            .persistent()
            .set(&DataKey::Resolution(question_id), &resolution);

        escalated.resolved = true;
        env.storage()
            .persistent()
            .set(&DataKey::EscalatedQuestion(question_id), &escalated);

        env.storage()
            .persistent()
            .remove(&DataKey::PendingResolution(question_id));

        env.events().publish(
            (Symbol::new(&env, "escalate_resolved"), question_id),
            (outcome, resolution.resolved_at),
        );

        Ok(())
    }

    /// Fetch the escalation record for a question, if any.
    pub fn get_escalated_question(env: Env, question_id: u64) -> Option<EscalatedQuestion> {
        env.storage()
            .persistent()
            .get(&DataKey::EscalatedQuestion(question_id))
    }
}

// -----------------------------------------------------------------------
// #50 / #97  Bonded challenger + dispute-window finality
// -----------------------------------------------------------------------
//
// resolve_challengeable() splits the old single-call resolve() into a
// two-phase flow: the resolver proposes an outcome and posts a bond, and a
// dispute window opens during which a challenger may post a matching bond
// to dispute the proposed outcome. If the window elapses without a
// challenge, `finalize_resolve` commits the proposed outcome. If a
// challenge is posted, `dispute_resolve` records the dispute and
// `settle_disputed_bond` distributes the bonds according to the final
// outcome. `admin_override_resolution` allows the admin to settle a
// disputed question directly in exceptional circumstances.

#[contractimpl]
impl OracleEscrow {
    /// Propose a resolution outcome and open the dispute window.
    ///
    /// The resolver must post a bond equal to the configured challenge bond.
    /// The proposed outcome is stored as a `PendingResolution` and is not
    /// final until `finalize_resolve` is called after the dispute window
    /// elapses without a challenge.
    pub fn resolve_challengeable(
        env: Env,
        resolver: Address,
        question_id: u64,
        outcome: ResolutionOutcome,
    ) -> Result<(), ContractError> {
        resolver.require_auth();

        let question: Question = env
            .storage()
            .persistent()
            .get(&DataKey::Question(question_id))
            .ok_or(ContractError::QuestionNotFound)?;

        if question.resolved {
            return Err(ContractError::AlreadyResolved);
        }

        if env
            .storage()
            .persistent()
            .has(&DataKey::PendingResolution(question_id))
        {
            return Err(ContractError::ResolutionPending);
        }

        let bond_amount: i128 = env
            .storage()
            .instance()
            .get(&DataKey::ChallengeBond)
            .unwrap_or(0);

        if bond_amount > 0 {
            let token: Address = env
                .storage()
                .instance()
                .get(&DataKey::RewardToken)
                .ok_or(ContractError::NotInitialized)?;
            let client = soroban_sdk::token::Client::new(&env, &token);
            client.transfer(&resolver, &env.current_contract_address(), &bond_amount);
        }

        let now = env.ledger().timestamp();
        let window: u64 = env
            .storage()
            .instance()
            .get(&DataKey::DisputeWindow)
            .unwrap_or(0);

        let pending = PendingResolution {
            question_id,
            resolver: resolver.clone(),
            outcome,
            proposed_at: now,
            dispute_deadline: now.saturating_add(window),
            challenged: false,
            challenger: None,
            challenger_bond: 0,
        };

        env.storage()
            .persistent()
            .set(&DataKey::PendingResolution(question_id), &pending);

        env.events().publish(
            (Symbol::new(&env, "resolution_proposed"), question_id),
            (resolver, outcome, pending.dispute_deadline),
        );

        Ok(())
    }

    /// Post a challenger bond to dispute a pending resolution.
    ///
    /// Must be called before the dispute deadline. The challenger posts a
    /// bond equal to the resolver's bond. Only one challenge is permitted
    /// per pending resolution.
    pub fn post_challenge_bond(
        env: Env,
        challenger: Address,
        question_id: u64,
    ) -> Result<(), ContractError> {
        challenger.require_auth();

        let mut pending: PendingResolution = env
            .storage()
            .persistent()
            .get(&DataKey::PendingResolution(question_id))
            .ok_or(ContractError::NoPendingResolution)?;

        if pending.challenged {
            return Err(ContractError::AlreadyChallenged);
        }

        let now = env.ledger().timestamp();
        if now > pending.dispute_deadline {
            return Err(ContractError::DisputeWindowClosed);
        }

        let bond_amount: i128 = env
            .storage()
            .instance()
            .get(&DataKey::ChallengeBond)
            .unwrap_or(0);

        if bond_amount > 0 {
            let token: Address = env
                .storage()
                .instance()
                .get(&DataKey::RewardToken)
                .ok_or(ContractError::NotInitialized)?;
            let client = soroban_sdk::token::Client::new(&env, &token);
            client.transfer(&challenger, &env.current_contract_address(), &bond_amount);
        }

        pending.challenged = true;
        pending.challenger = Some(challenger.clone());
        pending.challenger_bond = bond_amount;

        env.storage()
            .persistent()
            .set(&DataKey::PendingResolution(question_id), &pending);

        env.storage()
            .persistent()
            .set(&DataKey::ChallengerBond(question_id), &bond_amount);

        env.events().publish(
            (Symbol::new(&env, "challenge_posted"), question_id),
            (challenger, bond_amount),
        );

        Ok(())
    }

    /// Record a dispute against a challenged pending resolution.
    ///
    /// Admin-gated. Marks the pending resolution as disputed so that it can
    /// be settled via `settle_disputed_bond` or `admin_override_resolution`.
    pub fn dispute_resolve(
        env: Env,
        admin: Address,
        question_id: u64,
    ) -> Result<(), ContractError> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::NotInitialized)?;
        if admin != stored_admin {
            return Err(ContractError::Unauthorized);
        }

        let pending: PendingResolution = env
            .storage()
            .persistent()
            .get(&DataKey::PendingResolution(question_id))
            .ok_or(ContractError::NoPendingResolution)?;

        if !pending.challenged {
            return Err(ContractError::NotChallenged);
        }

        env.events().publish(
            (Symbol::new(&env, "dispute_recorded"), question_id),
            (pending.resolver, pending.challenger),
        );

        Ok(())
    }

    /// Settle the bonds for a disputed resolution.
    ///
    /// Admin-gated. The winning side receives both bonds; the losing side
    /// forfeits its bond. The final outcome is written to the question's
    /// resolution and the pending resolution is cleared.
    pub fn settle_disputed_bond(
        env: Env,
        admin: Address,
        question_id: u64,
        outcome: ResolutionOutcome,
    ) -> Result<(), ContractError> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::NotInitialized)?;
        if admin != stored_admin {
            return Err(ContractError::Unauthorized);
        }

        let pending: PendingResolution = env
            .storage()
            .persistent()
            .get(&DataKey::PendingResolution(question_id))
            .ok_or(ContractError::NoPendingResolution)?;

        if !pending.challenged {
            return Err(ContractError::NotChallenged);
        }

        let resolver_won = pending.outcome == outcome;
        let bond_amount: i128 = env
            .storage()
            .instance()
            .get(&DataKey::ChallengeBond)
            .unwrap_or(0);

        if bond_amount > 0 {
            let token: Address = env
                .storage()
                .instance()
                .get(&DataKey::RewardToken)
                .ok_or(ContractError::NotInitialized)?;
            let client = soroban_sdk::token::Client::new(&env, &token);
            let total = bond_amount.saturating_mul(2);
            if resolver_won {
                client.transfer(&env.current_contract_address(), &pending.resolver, &total);
            } else if let Some(challenger) = pending.challenger.clone() {
                client.transfer(&env.current_contract_address(), &challenger, &total);
            }
        }

        let mut resolution: Resolution = env
            .storage()
            .persistent()
            .get(&DataKey::Resolution(question_id))
            .unwrap_or(Resolution {
                outcome,
                status: ResolutionStatus::Finalized,
                resolved_at: env.ledger().timestamp(),
            });

        resolution.outcome = outcome;
        resolution.status = ResolutionStatus::Finalized;
        resolution.resolved_at = env.ledger().timestamp();

        env.storage()
            .persistent()
            .set(&DataKey::Resolution(question_id), &resolution);

        env.storage()
            .persistent()
            .remove(&DataKey::PendingResolution(question_id));
        env.storage()
            .persistent()
            .remove(&DataKey::ChallengerBond(question_id));

        env.events().publish(
            (Symbol::new(&env, "dispute_settled"), question_id),
            (outcome, resolver_won),
        );

        Ok(())
    }

    /// Admin override for a disputed resolution.
    ///
    /// Admin-gated. Forces a final outcome for a question with a pending
    /// resolution, refunding the resolver's bond and clearing the pending
    /// state. Intended for exceptional circumstances only.
    pub fn admin_override_resolution(
        env: Env,
        admin: Address,
        question_id: u64,
        outcome: ResolutionOutcome,
    ) -> Result<(), ContractError> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::NotInitialized)?;
        if admin != stored_admin {
            return Err(ContractError::Unauthorized);
        }

        let pending: PendingResolution = env
            .storage()
            .persistent()
            .get(&DataKey::PendingResolution(question_id))
            .ok_or(ContractError::NoPendingResolution)?;

        let bond_amount: i128 = env
            .storage()
            .instance()
            .get(&DataKey::ChallengeBond)
            .unwrap_or(0);

        if bond_amount > 0 {
            let token: Address = env
                .storage()
                .instance()
                .get(&DataKey::RewardToken)
                .ok_or(ContractError::NotInitialized)?;
            let client = soroban_sdk::token::Client::new(&env, &token);
            client.transfer(
                &env.current_contract_address(),
                &pending.resolver,
                &bond_amount,
            );
            if let Some(challenger) = pending.challenger.clone() {
                client.transfer(
                    &env.current_contract_address(),
                    &challenger,
                    &pending.challenger_bond,
                );
            }
        }

        let mut resolution: Resolution = env
            .storage()
            .persistent()
            .get(&DataKey::Resolution(question_id))
            .unwrap_or(Resolution {
                outcome,
                status: ResolutionStatus::Finalized,
                resolved_at: env.ledger().timestamp(),
            });

        resolution.outcome = outcome;
        resolution.status = ResolutionStatus::Finalized;
        resolution.resolved_at = env.ledger().timestamp();

        env.storage()
            .persistent()
            .set(&DataKey::Resolution(question_id), &resolution);

        env.storage()
            .persistent()
            .remove(&DataKey::PendingResolution(question_id));
        env.storage()
            .persistent()
            .remove(&DataKey::ChallengerBond(question_id));

        env.events().publish(
            (Symbol::new(&env, "resolution_overridden"), question_id),
            (outcome, resolution.resolved_at),
        );

        Ok(())
    }

    /// Finalize a pending resolution once the dispute window has elapsed.
    ///
    /// If the pending resolution was challenged, finalization is rejected
    /// and the dispute must be settled via `settle_disputed_bond` or
    /// `admin_override_resolution`.
    pub fn finalize_resolve(env: Env, question_id: u64) -> Result<(), ContractError> {
        let pending_res: PendingResolution = env
            .storage()
            .persistent()
            .get(&DataKey::PendingResolution(question_id))
            .ok_or(ContractError::NoPendingResolution)?;

        if pending_res.challenged {
            return Err(ContractError::Challenged);
        }

        let now = env.ledger().timestamp();
        if now < pending_res.dispute_deadline {
            return Err(ContractError::DisputeWindowOpen);
        }

        let mut resolution: Resolution = env
            .storage()
            .persistent()
            .get(&DataKey::Resolution(question_id))
            .unwrap_or(Resolution {
                outcome: pending_res.outcome,
                status: ResolutionStatus::Finalized,
                resolved_at: now,
            });

        resolution.outcome = pending_res.outcome;
        resolution.status = ResolutionStatus::Finalized;
        resolution.resolved_at = now;

        env.storage()
            .persistent()
            .set(&DataKey::Resolution(question_id), &resolution);

        let bond_amount: i128 = env
            .storage()
            .instance()
            .get(&DataKey::ChallengeBond)
            .unwrap_or(0);

        if bond_amount > 0 {
            let token: Address = env
                .storage()
                .instance()
                .get(&DataKey::RewardToken)
                .ok_or(ContractError::NotInitialized)?;
            let client = soroban_sdk::token::Client::new(&env, &token);
            client.transfer(
                &env.current_contract_address(),
                &pending_res.resolver,
                &bond_amount,
            );
        }

        env.storage()
            .persistent()
            .remove(&DataKey::PendingResolution(question_id));

        env.events().publish(
            (Symbol::new(&env, "resolution_finalized"), question_id),
            (pending_res.outcome, now),
        );

        Ok(())
    }

    /// Fetch the pending resolution for a question, if any.
    pub fn get_pending_resolution(env: Env, question_id: u64) -> Option<PendingResolution> {
        env.storage()
            .persistent()
            .get(&DataKey::PendingResolution(question_id))
    }

    /// Fetch the challenger bond amount for a question, if any.
    pub fn get_challenger_bond(env: Env, question_id: u64) -> Option<i128> {
        env.storage()
            .persistent()
            .get(&DataKey::ChallengerBond(question_id))
    }
}