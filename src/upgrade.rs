use soroban_sdk::{BytesN, Env};

use crate::{
    ContractError, DataKey, OracleEscrow, PendingUpgrade, CONTRACT_VERSION, UPGRADE_DELAY_LEDGERS,
};

#[soroban_sdk::contractimpl]
impl OracleEscrow {
    /// Propose a contract upgrade to `new_wasm_hash`.
    ///
    /// The upgrade cannot be executed until `UPGRADE_DELAY_LEDGERS` ledgers have
    /// elapsed, giving users time to exit if they disagree with the change.
    pub fn propose_upgrade(env: Env, new_wasm_hash: BytesN<32>) -> Result<(), ContractError> {
        Self::require_admin(&env)?;
        let executable_at = env.ledger().sequence().saturating_add(UPGRADE_DELAY_LEDGERS);
        let upgrade = PendingUpgrade {
            wasm_hash: new_wasm_hash.clone(),
            executable_at,
        };
        env.storage().instance().set(&DataKey::PendingUpgrade, &upgrade);
        env.events()
            .publish((soroban_sdk::symbol_short!("upgrade"), soroban_sdk::symbol_short!("proposed")), (new_wasm_hash, executable_at));
        Ok(())
    }

    /// Cancel a pending upgrade. Admin only.
    pub fn cancel_upgrade(env: Env) -> Result<(), ContractError> {
        Self::require_admin(&env)?;
        let pending = Self::pending_upgrade(&env)?;
        env.storage().instance().remove(&DataKey::PendingUpgrade);
        env.events().publish(
            (soroban_sdk::symbol_short!("upgrade"), soroban_sdk::symbol_short!("cancel")),
            pending.wasm_hash,
        );
        Ok(())
    }

    /// Execute a pending upgrade once the timelock has elapsed. Admin only.
    pub fn execute_upgrade(env: Env) -> Result<(), ContractError> {
        Self::require_admin(&env)?;
        let pending = Self::pending_upgrade(&env)?;
        if env.ledger().sequence() < pending.executable_at {
            return Err(ContractError::UpgradeNotReady);
        }
        env.storage().instance().remove(&DataKey::PendingUpgrade);
        env.deployer().update_current_contract_wasm(pending.wasm_hash.clone());
        env.events().publish(
            (soroban_sdk::symbol_short!("upgrade"), soroban_sdk::symbol_short!("executed")),
            pending.wasm_hash,
        );
        Ok(())
    }

    /// Return the currently pending upgrade, if any.
    pub fn get_pending_upgrade(env: Env) -> Option<PendingUpgrade> {
        env.storage().instance().get(&DataKey::PendingUpgrade)
    }

    /// Return the contract version.
    pub fn version(_env: Env) -> u32 {
        CONTRACT_VERSION
    }
}

impl OracleEscrow {
    fn pending_upgrade(env: &Env) -> Result<PendingUpgrade, ContractError> {
        env.storage()
            .instance()
            .get(&DataKey::PendingUpgrade)
            .ok_or(ContractError::NoUpgradePending)
    }
}