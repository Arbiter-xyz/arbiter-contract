use soroban_sdk::{Address, BytesN, Env};

use crate::{ContractError, DataKey, OracleEscrow};

#[contractimpl]
impl OracleEscrow {
    /// Register a passkey public key for a worker.
    ///
    /// The key is stored as a 65-byte uncompressed secp256k1 public key.
    pub fn register_passkey(
        env: Env,
        worker: Address,
        pubkey: BytesN<65>,
    ) -> Result<(), ContractError> {
        worker.require_auth();
        env.storage()
            .persistent()
            .set(&DataKey::PasskeyPubkey(worker), &pubkey);
        Ok(())
    }

    /// Return the passkey public key registered for a worker, if any.
    pub fn get_passkey_pubkey(env: Env, worker: Address) -> Option<BytesN<65>> {
        env.storage()
            .persistent()
            .get(&DataKey::PasskeyPubkey(worker))
    }

    /// Verify a passkey authentication payload for a worker.
    pub fn verify_passkey_auth(
        env: Env,
        worker: Address,
        message_hash: BytesN<32>,
        signature: BytesN<64>,
    ) -> bool {
        let pubkey: Option<BytesN<65>> = env
            .storage()
            .persistent()
            .get(&DataKey::PasskeyPubkey(worker));
        match pubkey {
            Some(pubkey) => Self::verify_secp256k1_signature(&env, &pubkey, &message_hash, &signature),
            None => false,
        }
    }

    /// Set the address authorized to attest KYC status.
    pub fn set_kyc_attestor(env: Env, attestor: Address) -> Result<(), ContractError> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::NotInitialized)?;
        admin.require_auth();
        env.storage()
            .instance()
            .set(&DataKey::KycAttestor, &attestor);
        Ok(())
    }

    /// Return the configured KYC attestor, if any.
    pub fn get_kyc_attestor(env: Env) -> Option<Address> {
        env.storage().instance().get(&DataKey::KycAttestor)
    }

    /// Attest that a subject has passed KYC until the given expiry ledger.
    pub fn attest_kyc(
        env: Env,
        attestor: Address,
        subject: Address,
        expiry: u32,
    ) -> Result<(), ContractError> {
        attestor.require_auth();
        let configured: Option<Address> = env.storage().instance().get(&DataKey::KycAttestor);
        if configured != Some(attestor) {
            return Err(ContractError::Unauthorized);
        }
        env.storage()
            .persistent()
            .set(&DataKey::KycAttestation(subject), &expiry);
        Ok(())
    }

    /// Return whether a subject currently has a valid KYC attestation.
    pub fn is_kyc_verified(env: Env, subject: Address) -> bool {
        let expiry: Option<u32> = env
            .storage()
            .persistent()
            .get(&DataKey::KycAttestation(subject));
        match expiry {
            Some(expiry) => env.ledger().sequence() <= expiry,
            None => false,
        }
    }

    /// Return the claim associated with a worker, if any.
    pub fn get_claim(env: Env, worker: Address) -> Option<crate::Claim> {
        env.storage()
            .persistent()
            .get(&DataKey::Claim(worker))
    }
}

impl OracleEscrow {
    fn verify_secp256k1_signature(
        env: &Env,
        pubkey: &BytesN<65>,
        message_hash: &BytesN<32>,
        signature: &BytesN<64>,
    ) -> bool {
        env.crypto()
            .secp256k1_verify(message_hash, signature, pubkey)
            .is_ok()
    }
}