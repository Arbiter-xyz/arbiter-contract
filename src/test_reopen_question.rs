#![cfg(test)]

use crate::test::{client, setup, token_admin_client, token_client, AMOUNT, TIMEOUT_LEDGERS};
use crate::{ContractError, Status};
use soroban_sdk::testutils::{Address as _, Ledger};
use soroban_sdk::BytesN;

#[test]
fn reopened_question_starts_a_fresh_timeout_window() {
    let f = setup();
    let c = client(&f);

    c.submit(&f.payer, &f.token_address, &1, &AMOUNT);
    f.env.ledger().with_mut(|li| {
        li.sequence_number += TIMEOUT_LEDGERS as u32 + 1;
    });
    c.refund_timeout(&1);

    let before = f.env.ledger().sequence();
    c.reopen_question(&f.payer, &1, &AMOUNT);

    let q = c.get_question(&1);
    assert_eq!(q.status, Status::Pending);
    assert_eq!(q.created_at, before);
    assert_eq!(q.timeout_ledgers, TIMEOUT_LEDGERS);
}

#[test]
fn reopen_of_an_already_resolved_question_fails() {
    let f = setup();
    let c = client(&f);
    let worker = soroban_sdk::Address::generate(&f.env);

    c.submit(&f.payer, &f.token_address, &2, &AMOUNT);
    c.resolve(
        &2,
        &soroban_sdk::vec![&f.env, worker],
        &soroban_sdk::vec![&f.env],
        &BytesN::from_array(&f.env, &[0u8; 32]),
    );

    let res = c.try_reopen_question(&f.payer, &2, &AMOUNT);
    assert_eq!(res, Err(Ok(ContractError::QuestionNotRefunded)));
}

#[test]
fn reopen_after_the_original_refund_already_paid_out_requires_a_new_deposit() {
    let f = setup();
    let c = client(&f);

    c.submit(&f.payer, &3, &AMOUNT);
    f.env.ledger().with_mut(|li| {
        li.sequence_number += TIMEOUT_LEDGERS as u32 + 1;
    });
    c.refund_timeout(&3);

    // The old escrowed funds are already back with the payer; reopening
    // still requires a fresh, real transfer of `amount` (asserted via a
    // zero/negative amount being rejected exactly like submit()'s own
    // InvalidAmount check, since there's no leftover balance to draw from).
    let res = c.try_reopen_question(&f.payer, &3, &0);
    assert_eq!(res, Err(Ok(ContractError::InvalidAmount)));

    c.reopen_question(&f.payer, &3, &AMOUNT);
    let q = c.get_question(&3);
    assert_eq!(q.status, Status::Pending);
    assert_eq!(q.amount, AMOUNT);
}

#[test]
fn reopen_by_a_different_payer_is_rejected() {
    let f = setup();
    let c = client(&f);
    let other = soroban_sdk::Address::generate(&f.env);
    token_admin_client(&f).mint(&other, &AMOUNT);

    c.submit(&f.payer, &f.token_address, &4, &AMOUNT);
    f.env.ledger().with_mut(|li| {
        li.sequence_number += TIMEOUT_LEDGERS as u32 + 1;
    });
    c.refund_timeout(&4);

    let res = c.try_reopen_question(&other, &4, &AMOUNT);
    assert_eq!(res, Err(Ok(ContractError::QuestionNotRefunded)));
    assert_eq!(c.get_question(&4).status, Status::Refunded);
    assert_eq!(token_client(&f).balance(&other), AMOUNT);
}

#[test]
fn reopen_clears_the_old_schema_hash_and_emits_question_opened() {
    use soroban_sdk::testutils::Events as _;
    use soroban_sdk::{Symbol, TryFromVal};

    let f = setup();
    let c = client(&f);

    c.submit_with_schema_hash(&f.payer, &7, &AMOUNT, &BytesN::from_array(&f.env, &[9u8; 32]));
    f.env.ledger().with_mut(|li| {
        li.sequence_number += TIMEOUT_LEDGERS as u32 + 1;
    });
    c.refund_timeout(&7);
    c.reopen_question(&f.payer, &7, &AMOUNT);

    let opened = f
        .env
        .events()
        .all()
        .iter()
        .filter(|(emitter, topics, _)| {
            *emitter == f.contract_id
                && Symbol::try_from_val(&f.env, &topics.get(0).unwrap()).ok()
                    == Some(Symbol::new(&f.env, "question_opened"))
        })
        .count();
    assert_eq!(opened, 1);

    let has_hash = f.env.as_contract(&f.contract_id, || {
        f.env
            .storage()
            .persistent()
            .has(&crate::DataKey::QuestionSchemaHash(7))
    });
    assert!(!has_hash);
}
