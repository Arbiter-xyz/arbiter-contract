use soroban_sdk::{Address, Env};

use crate::{DataKey, Error, OracleEscrow};

// ---- #92: owed balance as collateral -----------------------------
//
// Scoped down per the issue's out-of-scope note: no liquidation logic,
// no price oracle — purely the lock/lien primitive. The lock is a FIXED
// amount (not a percentage), so if resolve() credits more Owed after a
// lock, the locked amount stays exactly what was locked.

#[contractimpl]
impl OracleEscrow {
    /// Set the lending authority address (admin only).
    pub fn set_lending_authority(env: Env, authority: Address) -> Result<(), Error> {
        let admin = crate::admin(&env)?;
        admin.require_auth();
        env.storage()
            .instance()
            .set(&DataKey::LendingAuthority, &authority);
        Ok(())
    }

    /// Lock a fixed amount of a borrower's owed balance as collateral.
    /// Callable only by the lending authority.
    pub fn lock_owed(
        env: Env,
        borrower: Address,
        amount: i128,
    ) -> Result<i128, Error> {
        Self::require_lending_authority(&env)?;
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        let owed: i128 = env
            .storage()
            .persistent()
            .get(&DataKey::Owed(borrower.clone()))
            .unwrap_or(0);
        let locked: i128 = env
            .storage()
            .persistent()
            .get(&DataKey::LockedOwed(borrower.clone()))
            .unwrap_or(0);
        let new_locked = locked.checked_add(amount).ok_or(Error::Overflow)?;
        if new_locked > owed {
            return Err(Error::InsufficientOwed);
        }
        env.storage()
            .persistent()
            .set(&DataKey::LockedOwed(borrower), &new_locked);
        Ok(new_locked)
    }

    /// Release a fixed amount of a borrower's locked owed balance.
    /// Callable only by the lending authority.
    pub fn release_owed(
        env: Env,
        borrower: Address,
        amount: i128,
    ) -> Result<i128, Error> {
        Self::require_lending_authority(&env)?;
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        let locked: i128 = env
            .storage()
            .persistent()
            .get(&DataKey::LockedOwed(borrower.clone()))
            .unwrap_or(0);
        if amount > locked {
            return Err(Error::InsufficientLocked);
        }
        let new_locked = locked - amount;
        env.storage()
            .persistent()
            .set(&DataKey::LockedOwed(borrower), &new_locked);
        Ok(new_locked)
    }

    /// Get the amount of a borrower's owed balance currently locked.
    pub fn get_locked_owed(env: Env, borrower: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&DataKey::LockedOwed(borrower))
            .unwrap_or(0)
    }
}

impl OracleEscrow {
    /// Require that the caller is the configured lending authority.
    pub(crate) fn require_lending_authority(env: &Env) -> Result<Address, Error> {
        let authority: Address = env
            .storage()
            .instance()
            .get(&DataKey::LendingAuthority)
            .ok_or(Error::Unauthorized)?;
        authority.require_auth();
        Ok(authority)
    }
}