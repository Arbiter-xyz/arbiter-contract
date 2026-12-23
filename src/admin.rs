use soroban_sdk::{Address, Env};

use crate::{ContractError, DataKey, OracleEscrow};

#[contractimpl]
impl OracleEscrow {
    pub fn set_admin(env: Env, new_admin: Address) -> Result<(), ContractError> {
        Self::require_admin(&env)?;
        Self::schedule_admin_rotation(&env, new_admin)
    }

    pub fn propose_admin_rotation(env: Env, new_admin: Address) -> Result<(), ContractError> {
        Self::require_admin(&env)?;
        Self::schedule_admin_rotation(&env, new_admin)
    }

    pub fn cancel_admin_rotation(env: Env) -> Result<(), ContractError> {
        Self::require_admin(&env)?;
        env.storage().instance().remove(&DataKey::PendingAdmin);
        Ok(())
    }

    pub fn execute_admin_rotation(env: Env) -> Result<(), ContractError> {
        Self::require_admin(&env)?;
        let pending_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::PendingAdmin)
            .ok_or(ContractError::NoPendingAdmin)?;
        env.storage().instance().set(&DataKey::Admin, &pending_admin);
        env.storage().instance().remove(&DataKey::PendingAdmin);
        Ok(())
    }

    pub fn get_pending_admin_rotation(env: Env) -> Option<Address> {
        env.storage().instance().get(&DataKey::PendingAdmin)
    }

    pub fn set_resolver(env: Env, resolver: Address) -> Result<(), ContractError> {
        Self::require_admin(&env)?;
        env.storage().instance().set(&DataKey::Resolver, &resolver);
        Ok(())
    }

    pub fn get_resolver(env: Env) -> Option<Address> {
        env.storage().instance().get(&DataKey::Resolver)
    }
}

impl OracleEscrow {
    pub(crate) fn require_admin(env: &Env) -> Result<(), ContractError> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::AdminNotSet)?;
        admin.require_auth();
        Ok(())
    }

    pub(crate) fn require_resolver_or_admin(env: &Env) -> Result<(), ContractError> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::AdminNotSet)?;
        let resolver: Option<Address> = env.storage().instance().get(&DataKey::Resolver);
        if let Some(resolver) = resolver {
            if resolver == admin {
                admin.require_auth();
                return Ok(());
            }
            resolver.require_auth();
            return Ok(());
        }
        admin.require_auth();
        Ok(())
    }

    pub(crate) fn schedule_admin_rotation(
        env: &Env,
        new_admin: Address,
    ) -> Result<(), ContractError> {
        let current_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::AdminNotSet)?;
        if new_admin == current_admin {
            return Err(ContractError::SameAdmin);
        }
        env.storage()
            .instance()
            .set(&DataKey::PendingAdmin, &new_admin);
        Ok(())
    }
}