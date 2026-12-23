use soroban_sdk::{Address, Env};

use crate::{
    errors::ContractError,
    events,
    types::{Asset, OwedLock},
    OracleEscrow,
};

#[contractimpl]
impl OracleEscrow {
    /// Withdraw `amount` of the native asset from `worker`'s balance.
    pub fn withdraw(env: Env, worker: Address, amount: i128) -> Result<i128, ContractError> {
        worker.require_auth();
        Self::do_withdraw(&env, &worker, &worker, amount)
    }

    /// Withdraw `amount` of `asset` from `worker`'s balance.
    pub fn withdraw_asset(
        env: Env,
        worker: Address,
        asset: Asset,
        amount: i128,
    ) -> Result<i128, ContractError> {
        worker.require_auth();
        Self::do_withdraw_for_token(&env, &worker, &worker, &asset, amount)
    }

    /// Withdraw `amount` of the native asset from `worker`'s balance to `to`.
    pub fn withdraw_to(
        env: Env,
        worker: Address,
        to: Address,
        amount: i128,
    ) -> Result<i128, ContractError> {
        worker.require_auth();
        Self::do_withdraw(&env, &worker, &to, amount)
    }

    /// Withdraw `amount` of `asset` from `worker`'s balance to `to`.
    pub fn withdraw_to_asset(
        env: Env,
        worker: Address,
        to: Address,
        asset: Asset,
        amount: i128,
    ) -> Result<i128, ContractError> {
        worker.require_auth();
        Self::do_withdraw_for_token(&env, &worker, &to, &asset, amount)
    }

    /// Returns the amount currently owed to `worker` in the native asset.
    pub fn get_owed(env: Env, worker: Address) -> i128 {
        OwedLock::get_owed(&env, &worker)
    }

    /// Returns the amount currently owed to `worker` in `asset`.
    pub fn get_owed_asset(env: Env, worker: Address, asset: Asset) -> i128 {
        OwedLock::get_owed_asset(&env, &worker, &asset)
    }
}

impl OracleEscrow {
    fn do_withdraw(
        env: &Env,
        worker: &Address,
        to: &Address,
        amount: i128,
    ) -> Result<i128, ContractError> {
        let asset = Asset::Native;
        Self::do_withdraw_for_token(env, worker, to, &asset, amount)
    }

    fn do_withdraw_for_token(
        env: &Env,
        worker: &Address,
        to: &Address,
        asset: &Asset,
        amount: i128,
    ) -> Result<i128, ContractError> {
        if amount <= 0 {
            return Err(ContractError::InvalidAmount);
        }

        let owed = OwedLock::get_owed_asset(env, worker, asset);
        if amount > owed {
            return Err(ContractError::InsufficientBalance);
        }

        OwedLock::set_owed_asset(env, worker, asset, owed - amount);
        asset.transfer(env, to, amount);

        events::withdraw(env, worker, to, asset, amount);

        Ok(owed - amount)
    }
}