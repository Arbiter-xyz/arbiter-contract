use soroban_sdk::{Address, Env};

use crate::{ContractError, OracleEscrow, StakeInfo};

#[soroban_sdk::contractimpl]
impl OracleEscrow {
    pub fn stake(env: Env, worker: Address, amount: i128) -> Result<(), ContractError> {
        Self::require_not_paused(&env)?;
        worker.require_auth();
        if amount <= 0 {
            return Err(ContractError::InvalidAmount);
        }
        let token = Self::token(&env)?;
        Self::stake_asset(env, worker, token, amount)
    }

    pub fn stake_asset(
        env: Env,
        worker: Address,
        token: Address,
        amount: i128,
    ) -> Result<(), ContractError> {
        Self::require_not_paused(&env)?;
        worker.require_auth();
        if amount <= 0 {
            return Err(ContractError::InvalidAmount);
        }
        let token_client = soroban_sdk::token::Client::new(&env, &token);
        token_client.transfer(&worker, &env.current_contract_address(), &amount);

        let mut info = Self::stake_info_for_token(&env, &token, &worker).unwrap_or_default();
        Self::mature_warming(&env, &token, &worker, &mut info);
        Self::add_warming(&env, &token, &worker, &mut info, amount);
        Self::save_stake_info_for_token(&env, &token, &worker, &info);
        Ok(())
    }

    pub fn begin_unstake(env: Env, worker: Address, amount: i128) -> Result<(), ContractError> {
        Self::require_not_paused(&env)?;
        worker.require_auth();
        if amount <= 0 {
            return Err(ContractError::InvalidAmount);
        }
        let token = Self::token(&env)?;
        Self::begin_unstake_asset(env, worker, token, amount)
    }

    pub fn begin_unstake_asset(
        env: Env,
        worker: Address,
        token: Address,
        amount: i128,
    ) -> Result<(), ContractError> {
        Self::require_not_paused(&env)?;
        worker.require_auth();
        if amount <= 0 {
            return Err(ContractError::InvalidAmount);
        }
        let mut info = Self::stake_info_for_token(&env, &token, &worker).unwrap_or_default();
        Self::mature_warming(&env, &token, &worker, &mut info);
        if info.settled < amount {
            return Err(ContractError::InsufficientStake);
        }
        info.settled -= amount;
        Self::save_stake_info_for_token(&env, &token, &worker, &info);
        Self::add_unbonding(&env, &token, &worker, amount);
        Ok(())
    }

    pub fn complete_unstake(env: Env, worker: Address) -> Result<(), ContractError> {
        Self::require_not_paused(&env)?;
        worker.require_auth();
        let token = Self::token(&env)?;
        Self::complete_unstake_asset(env, worker, token)
    }

    pub fn complete_unstake_asset(
        env: Env,
        worker: Address,
        token: Address,
    ) -> Result<(), ContractError> {
        Self::require_not_paused(&env)?;
        worker.require_auth();
        let amount = Self::claim_unstake(env.clone(), worker.clone(), token.clone())?;
        if amount <= 0 {
            return Err(ContractError::InvalidAmount);
        }
        let token_client = soroban_sdk::token::Client::new(&env, &token);
        token_client.transfer(&env.current_contract_address(), &worker, &amount);
        Ok(())
    }

    pub fn claim_unstake(
        env: Env,
        worker: Address,
        token: Address,
    ) -> Result<i128, ContractError> {
        Self::require_not_paused(&env)?;
        worker.require_auth();
        let amount = Self::claim_matured_unbonding(&env, &token, &worker);
        Ok(amount)
    }

    pub fn get_stake(env: Env, worker: Address) -> i128 {
        let info = Self::stake_info(&env, &worker);
        info.settled + info.warming
    }

    pub fn get_matured_stake(env: Env, worker: Address) -> i128 {
        let info = Self::stake_info(&env, &worker);
        info.settled
    }

    pub fn get_effective_stake(env: Env, worker: Address) -> i128 {
        let info = Self::stake_info(&env, &worker);
        info.settled + info.warming
    }

    pub fn get_stake_info(env: Env, worker: Address) -> StakeInfo {
        Self::stake_info(&env, &worker)
    }

    pub fn get_stake_asset(env: Env, worker: Address, token: Address) -> i128 {
        let info = Self::stake_info_for_token(&env, &token, &worker).unwrap_or_default();
        info.settled + info.warming
    }

    pub fn get_matured_stake_asset(env: Env, worker: Address, token: Address) -> i128 {
        let info = Self::stake_info_for_token(&env, &token, &worker).unwrap_or_default();
        info.settled
    }

    pub fn get_stake_info_asset(env: Env, worker: Address, token: Address) -> StakeInfo {
        Self::stake_info_for_token(&env, &token, &worker).unwrap_or_default()
    }
}

impl OracleEscrow {
    fn stake_info(env: &Env, worker: &Address) -> StakeInfo {
        let Ok(token) = Self::token(env) else {
            return StakeInfo::default();
        };
        Self::stake_info_for_token(env, &token, worker).unwrap_or_default()
    }

    fn stake_info_for_token(
        env: &Env,
        token: &Address,
        worker: &Address,
    ) -> Option<StakeInfo> {
        let key = Self::stake_key(env, token, worker);
        env.storage().persistent().get(&key)
    }

    fn mature_warming(
        env: &Env,
        token: &Address,
        worker: &Address,
        info: &mut StakeInfo,
    ) {
        if info.warming <= 0 {
            return;
        }
        let now = env.ledger().timestamp();
        if now < info.warming_until {
            return;
        }
        info.settled += info.warming;
        info.warming = 0;
        info.warming_until = 0;
        Self::save_stake_info_for_token(env, token, worker, info);
    }

    fn add_warming(
        env: &Env,
        token: &Address,
        worker: &Address,
        info: &mut StakeInfo,
        amount: i128,
    ) {
        let now = env.ledger().timestamp();
        let warmup = Self::warmup_period(env);
        if info.warming > 0 && info.warming_until > now {
            info.warming += amount;
        } else {
            info.warming = amount;
            info.warming_until = now + warmup;
        }
        Self::save_stake_info_for_token(env, token, worker, info);
    }

    fn drain_warming(
        env: &Env,
        token: &Address,
        worker: &Address,
        info: &mut StakeInfo,
        amount: i128,
    ) -> i128 {
        let mut remaining = amount;
        let mut drained = 0i128;
        if info.warming > 0 && remaining > 0 {
            let take = if info.warming < remaining {
                info.warming
            } else {
                remaining
            };
            info.warming -= take;
            remaining -= take;
            drained += take;
            if info.warming == 0 {
                info.warming_until = 0;
            }
        }
        if info.settled > 0 && remaining > 0 {
            let take = if info.settled < remaining {
                info.settled
            } else {
                remaining
            };
            info.settled -= take;
            drained += take;
        }
        Self::save_stake_info_for_token(env, token, worker, info);
        drained
    }
}