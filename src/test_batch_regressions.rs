#![cfg(test)]

//! Regression tests for #634 (participant index for non-default assets),
//! #637 (monotonic KYC attestations) and #638 (admin_override_resolution
//! settles state before transferring).

extern crate std;

use super::*;
use crate::test::{client, fund_worker, setup, AMOUNT};
use ed25519_dalek::{Signer, SigningKey};
use soroban_sdk::testutils::{Address as _, Ledger};
use soroban_sdk::xdr::ToXdr;

fn second_asset(f: &crate::test::Fixture) -> Address {
    let other = f
        .env
        .register_stellar_asset_contract_v2(Address::generate(&f.env))
        .address();
    client(f).set_asset_allowed(&other, &true);
    other
}

fn is_tracked(f: &crate::test::Fixture, who: &Address) -> bool {
    let c = client(f);
    (0..c.get_participant_count()).any(|i| c.get_participant_at(&i).as_ref() == Some(who))
}

// ---- #634 ----

#[test]
fn stake_asset_tracks_participant() {
    let f = setup();
    let c = client(&f);
    let other = second_asset(&f);
    let worker = Address::generate(&f.env);
    token::StellarAssetClient::new(&f.env, &other).mint(&worker, &1_000_000);

    assert_eq!(c.get_participant_count(), 0);
    c.stake_asset(&worker, &other, &500_000);
    assert_eq!(c.get_participant_count(), 1);
    assert!(is_tracked(&f, &worker));
}

#[test]
fn deposit_asset_tracks_participant() {
    let f = setup();
    let c = client(&f);
    let other = second_asset(&f);
    token::StellarAssetClient::new(&f.env, &other).mint(&f.payer, &AMOUNT);

    let before = c.get_participant_count();
    c.deposit_asset(&f.payer, &other, &AMOUNT);
    assert_eq!(c.get_participant_count(), before + 1);
    assert!(is_tracked(&f, &f.payer));
}

#[test]
fn non_default_resolve_credit_tracks_participant() {
    let f = setup();
    let c = client(&f);
    let other = second_asset(&f);
    token::StellarAssetClient::new(&f.env, &other).mint(&f.payer, &AMOUNT);
    let worker = Address::generate(&f.env);

    c.submit_asset(&f.payer, &other, &1, &AMOUNT);
    c.resolve(
        &1,
        &Vec::from_array(&f.env, [worker.clone()]),
        &Vec::new(&f.env),
        &BytesN::from_array(&f.env, &[0u8; 32]),
    );
    assert!(is_tracked(&f, &worker));
}

#[test]
fn multi_asset_participant_is_tracked_once() {
    let f = setup();
    let c = client(&f);
    let other = second_asset(&f);
    let worker = Address::generate(&f.env);
    fund_worker(&f, &worker, 1_000_000);
    token::StellarAssetClient::new(&f.env, &other).mint(&worker, &1_000_000);

    c.stake(&worker, &400_000);
    c.stake_asset(&worker, &other, &400_000);
    c.deposit_asset(&worker, &other, &100_000);
    assert_eq!(c.get_participant_count(), 1);
}

// ---- #637 ----

fn sign_claim(
    env: &Env,
    key: &SigningKey,
    subject: &Address,
    expiry: u32,
) -> BytesN<64> {
    let mut message = subject.clone().to_xdr(env);
    message.append(&expiry.to_xdr(env));
    let raw: std::vec::Vec<u8> = message.iter().collect();
    BytesN::from_array(env, &key.sign(&raw).to_bytes())
}

#[test]
fn older_kyc_claim_cannot_shorten_a_newer_attestation() {
    let f = setup();
    let c = client(&f);
    let key = SigningKey::from_bytes(&[7u8; 32]);
    c.set_kyc_attestor(&BytesN::from_array(&f.env, &key.verifying_key().to_bytes()));

    let subject = Address::generate(&f.env);
    let now = f.env.ledger().sequence();
    let e1 = now + 100;
    let e2 = now + 1_000;
    let sig1 = sign_claim(&f.env, &key, &subject, e1);
    let sig2 = sign_claim(&f.env, &key, &subject, e2);

    c.attest_kyc(&subject, &e1, &sig1);
    c.attest_kyc(&subject, &e2, &sig2);

    // Replaying the older, still-unexpired claim is rejected.
    assert_eq!(
        c.try_attest_kyc(&subject, &e1, &sig1),
        Err(Ok(ContractError::InvalidKycExpiry))
    );

    // The newer expiry survives: still verified after e1 has passed.
    f.env.ledger().with_mut(|li| li.sequence_number = e1 + 1);
    assert!(c.is_kyc_verified(&subject));
}

#[test]
fn later_kyc_claim_still_extends_attestation() {
    let f = setup();
    let c = client(&f);
    let key = SigningKey::from_bytes(&[11u8; 32]);
    c.set_kyc_attestor(&BytesN::from_array(&f.env, &key.verifying_key().to_bytes()));

    let subject = Address::generate(&f.env);
    let now = f.env.ledger().sequence();
    c.attest_kyc(&subject, &(now + 10), &sign_claim(&f.env, &key, &subject, now + 10));
    c.attest_kyc(&subject, &(now + 20), &sign_claim(&f.env, &key, &subject, now + 20));

    f.env.ledger().with_mut(|li| li.sequence_number = now + 15);
    assert!(c.is_kyc_verified(&subject));
}

// ---- #638 ----

fn disputed_question(f: &crate::test::Fixture, worker: &Address) {
    let c = client(f);
    c.submit(&f.payer, &1, &AMOUNT);
    c.resolve_challengeable(
        &1,
        &Vec::from_array(&f.env, [worker.clone()]),
        &Vec::new(&f.env),
        &50,
    );
    c.dispute_resolve(&1);
}

#[test]
fn admin_override_refund_settles_and_cannot_be_replayed() {
    let f = setup();
    let c = client(&f);
    let worker = Address::generate(&f.env);
    disputed_question(&f, &worker);

    c.admin_override_resolution(&1, &Vec::new(&f.env), &Vec::new(&f.env));
    assert_eq!(c.get_question(&1).status, Status::Refunded);
    assert_eq!(
        c.try_admin_override_resolution(&1, &Vec::new(&f.env), &Vec::new(&f.env)),
        Err(Ok(ContractError::NoPendingResolution))
    );
    assert!(c.try_finalize_resolve(&1).is_err());
}

#[test]
fn admin_override_resolve_settles_and_cannot_be_replayed() {
    let f = setup();
    let c = client(&f);
    let worker = Address::generate(&f.env);
    disputed_question(&f, &worker);

    let workers = Vec::from_array(&f.env, [worker.clone()]);
    c.admin_override_resolution(&1, &workers, &Vec::new(&f.env));
    assert_eq!(c.get_question(&1).status, Status::Resolved);
    assert_eq!(
        c.try_admin_override_resolution(&1, &workers, &Vec::new(&f.env)),
        Err(Ok(ContractError::NoPendingResolution))
    );
    assert!(c.try_finalize_resolve(&1).is_err());
}
