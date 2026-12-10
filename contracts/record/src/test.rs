extern crate std;

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger as _, MockAuth, MockAuthInvoke},
    xdr::ScErrorType,
    Bytes, BytesN, Env, Error, Event as _, IntoVal,
};

/// The record wasm as built at M0, used as an upgrade target.
const M0_RECORD_WASM: &[u8] = include_bytes!("../../../testdata/m0_record.wasm");

fn deploy(env: &Env, admin: &Address) -> SavingsRecordClient<'static> {
    let id = env.register(SavingsRecord, (admin.clone(),));
    SavingsRecordClient::new(env, &id)
}

/// A record with every auth mocked, its factory set and one circle registered.
fn setup() -> (Env, Address, SavingsRecordClient<'static>, Address) {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let record = deploy(&env, &admin);
    let factory = Address::generate(&env);
    record.set_factory(&factory);
    let circle = Address::generate(&env);
    record.register_circle(&circle);
    (env, admin, record, circle)
}

/// Asserts a call failed on authorization, not on a contract error.
fn assert_auth_failure<T: core::fmt::Debug, C: core::fmt::Debug>(
    result: Result<T, Result<Error, C>>,
) {
    match result {
        Err(Ok(error)) => assert!(
            !error.is_type(ScErrorType::Contract),
            "expected an auth failure, got {error:?}"
        ),
        other => panic!("expected an auth failure, got {other:?}"),
    }
}

#[test]
fn constructor_stores_the_admin_and_leaves_the_factory_unset() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let record = deploy(&env, &admin);

    assert_eq!(record.admin(), admin);
    assert_eq!(record.factory(), None);
}

#[test]
fn set_factory_runs_once() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let record = deploy(&env, &admin);
    let factory = Address::generate(&env);

    record.set_factory(&factory);

    assert_eq!(env.auths()[0].0, admin);
    assert_eq!(
        env.events().all().filter_by_contract(&record.address),
        std::vec![FactorySet {
            factory: factory.clone()
        }
        .to_xdr(&env, &record.address)]
    );
    assert_eq!(record.factory(), Some(factory));
    assert_eq!(
        record.try_set_factory(&Address::generate(&env)),
        Err(Ok(RecordError::FactoryAlreadySet.into()))
    );
}

#[test]
fn set_factory_requires_the_admin() {
    let env = Env::default();
    let record = deploy(&env, &Address::generate(&env));
    let factory = Address::generate(&env);
    let result = record
        .mock_auths(&[MockAuth {
            address: &factory,
            invoke: &MockAuthInvoke {
                contract: &record.address,
                fn_name: "set_factory",
                args: (factory.clone(),).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_set_factory(&factory);
    assert_auth_failure(result);
    assert_eq!(record.factory(), None);
}

#[test]
fn register_circle_needs_the_factory_to_be_set() {
    let env = Env::default();
    env.mock_all_auths();
    let record = deploy(&env, &Address::generate(&env));
    assert_eq!(
        record.try_register_circle(&Address::generate(&env)),
        Err(Ok(RecordError::FactoryNotSet.into()))
    );
}

#[test]
fn register_circle_is_authorized_by_the_factory_and_runs_once_per_circle() {
    let (env, _admin, record, circle) = setup();
    let factory = record.factory().unwrap();
    let other = Address::generate(&env);

    record.register_circle(&other);

    assert_eq!(env.auths()[0].0, factory);
    assert_eq!(
        env.events().all().filter_by_contract(&record.address),
        std::vec![CircleRegistered {
            circle: other.clone()
        }
        .to_xdr(&env, &record.address)]
    );
    assert!(record.is_circle(&circle));
    assert!(record.is_circle(&other));
    assert!(!record.is_circle(&Address::generate(&env)));
    assert_eq!(
        record.try_register_circle(&other),
        Err(Ok(RecordError::CircleExists.into()))
    );
}

#[test]
fn register_circle_refuses_the_admin_or_anyone_but_the_factory() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let record = deploy(&env, &admin);
    record.set_factory(&Address::generate(&env));
    let circle = Address::generate(&env);

    let result = record
        .mock_auths(&[MockAuth {
            address: &admin,
            invoke: &MockAuthInvoke {
                contract: &record.address,
                fn_name: "register_circle",
                args: (circle.clone(),).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_register_circle(&circle);
    assert_auth_failure(result);
    assert!(!record.is_circle(&circle));
}

#[test]
fn log_counts_each_outcome_and_what_was_saved() {
    let (env, _admin, record, circle) = setup();
    let member = Address::generate(&env);

    record.log(&circle, &member, &1, &Outcome::OnTime, &100);
    assert_eq!(env.auths()[0].0, circle);
    assert_eq!(
        env.events().all().filter_by_contract(&record.address),
        std::vec![Logged {
            member: member.clone(),
            circle: circle.clone(),
            round: 1,
            outcome: Outcome::OnTime,
            amount: 100,
        }
        .to_xdr(&env, &record.address)]
    );
    record.log(&circle, &member, &2, &Outcome::Late, &100);
    record.log(&circle, &member, &3, &Outcome::Missed, &0);

    assert_eq!(
        record.summary(&member),
        Summary {
            on_time: 1,
            late: 1,
            missed: 1,
            saved: 200,
            circles_completed: 0,
            circles_defaulted: 0,
        }
    );
    assert_eq!(record.outcome(&circle, &member, &2), Some(Outcome::Late));
    assert_eq!(record.outcome(&circle, &member, &4), None);
}

#[test]
fn a_new_member_has_an_empty_summary() {
    let (env, _admin, record, _circle) = setup();
    assert_eq!(record.summary(&Address::generate(&env)), Summary::default());
}

#[test]
fn log_accepts_each_member_and_round_once() {
    let (env, _admin, record, circle) = setup();
    let member = Address::generate(&env);
    record.log(&circle, &member, &1, &Outcome::OnTime, &100);

    assert_eq!(
        record.try_log(&circle, &member, &1, &Outcome::Missed, &0),
        Err(Ok(RecordError::AlreadyLogged.into()))
    );
    assert_eq!(record.summary(&member).on_time, 1);
    assert_eq!(record.summary(&member).missed, 0);
}

#[test]
fn log_refuses_a_circle_the_factory_did_not_register() {
    let (env, _admin, record, _circle) = setup();
    let impostor = Address::generate(&env);
    let member = Address::generate(&env);
    assert_eq!(
        record.try_log(&impostor, &member, &1, &Outcome::OnTime, &100),
        Err(Ok(RecordError::NotCircle.into()))
    );
    assert_eq!(record.summary(&member), Summary::default());
}

#[test]
fn log_needs_the_circle_itself_to_sign() {
    let (env, admin, record, circle) = setup();
    let member = Address::generate(&env);
    let result = record
        .mock_auths(&[MockAuth {
            address: &admin,
            invoke: &MockAuthInvoke {
                contract: &record.address,
                fn_name: "log",
                args: (
                    circle.clone(),
                    member.clone(),
                    1u32,
                    Outcome::OnTime,
                    100i128,
                )
                    .into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_log(&circle, &member, &1, &Outcome::OnTime, &100);
    assert_auth_failure(result);
    assert_eq!(record.summary(&member), Summary::default());
}

#[test]
fn log_finish_counts_completed_and_defaulted_circles_once() {
    let (env, _admin, record, circle) = setup();
    let other_circle = Address::generate(&env);
    record.register_circle(&other_circle);
    let member = Address::generate(&env);
    let usdc = Address::generate(&env);
    let xlm = Address::generate(&env);

    record.log_finish(&circle, &member, &5, &50_000_000, &usdc, &false);
    assert_eq!(
        env.events().all().filter_by_contract(&record.address),
        std::vec![Finished {
            member: member.clone(),
            circle: circle.clone(),
            defaulted: false,
        }
        .to_xdr(&env, &record.address)]
    );
    record.log_finish(&other_circle, &member, &3, &10_000_000, &xlm, &true);

    let summary = record.summary(&member);
    assert_eq!(summary.circles_completed, 1);
    assert_eq!(summary.circles_defaulted, 1);
    assert_eq!(
        record.circle_entry(&circle, &member),
        Some(CircleEntry {
            circle: circle.clone(),
            members: 5,
            contribution: 50_000_000,
            asset: usdc.clone(),
            defaulted: false,
        })
    );
    assert_eq!(
        record.circle_entry(&other_circle, &member),
        Some(CircleEntry {
            circle: other_circle.clone(),
            members: 3,
            contribution: 10_000_000,
            asset: xlm.clone(),
            defaulted: true,
        })
    );
    let list = record.circles(&member, &0, &10);
    assert_eq!(list.len(), 2);
    assert_eq!(list.get(0), Some(circle.clone()));
    assert_eq!(list.get(1), Some(other_circle));
    assert_eq!(
        record.try_log_finish(&circle, &member, &5, &50_000_000, &usdc, &true),
        Err(Ok(RecordError::AlreadyLogged.into()))
    );
    assert_eq!(
        record.try_log_finish(
            &Address::generate(&env),
            &member,
            &5,
            &50_000_000,
            &usdc,
            &false
        ),
        Err(Ok(RecordError::NotCircle.into()))
    );
}

#[test]
fn circles_pages_correctly_across_multiple_pages() {
    let (env, _admin, record, _first) = setup();
    let member = Address::generate(&env);
    let asset = Address::generate(&env);
    let mut all_circles = std::vec::Vec::new();

    for i in 0..25u32 {
        let c = Address::generate(&env);
        record.register_circle(&c);
        record.log_finish(
            &c,
            &member,
            &(3 + (i % 5)),
            &((i64::from(i) + 1) as i128 * 100),
            &asset,
            &(i % 4 == 0),
        );
        all_circles.push(c);
    }

    let page0 = record.circles(&member, &0, &CIRCLE_PAGE_SIZE);
    assert_eq!(page0.len(), CIRCLE_PAGE_SIZE);
    assert_eq!(page0.get(0), Some(all_circles[0].clone()));
    assert_eq!(page0.get(19), Some(all_circles[19].clone()));

    let page1 = record.circles(&member, &CIRCLE_PAGE_SIZE, &CIRCLE_PAGE_SIZE);
    assert_eq!(page1.len(), 5);
    assert_eq!(page1.get(0), Some(all_circles[20].clone()));
    assert_eq!(page1.get(4), Some(all_circles[24].clone()));

    // Cross-page slice
    let cross = record.circles(&member, &18, &5);
    assert_eq!(cross.len(), 5);
    assert_eq!(cross.get(0), Some(all_circles[18].clone()));
    assert_eq!(cross.get(4), Some(all_circles[22].clone()));

    // Out of bounds and zero limit
    assert_eq!(record.circles(&member, &25, &10).len(), 0);
    assert_eq!(record.circles(&member, &0, &0).len(), 0);

    // Entry fields preserved
    let last = record.circle_entry(&all_circles[24], &member).unwrap();
    assert_eq!(last.members, 7);
    assert_eq!(last.contribution, 2500);
    assert_eq!(last.asset, asset);
    assert!(last.defaulted);
}

#[test]
fn transfer_admin_needs_both_admins_and_moves_the_role() {
    let (env, admin, record, _circle) = setup();
    let new_admin = Address::generate(&env);

    record.transfer_admin(&new_admin);

    let signers: std::vec::Vec<Address> = env.auths().into_iter().map(|auth| auth.0).collect();
    assert!(signers.contains(&admin) && signers.contains(&new_admin));
    assert_eq!(record.admin(), new_admin);
}

#[test]
fn an_upgrade_runs_only_after_its_delay() {
    let (env, admin, record, _circle) = setup();
    env.ledger().set_sequence_number(1_000);
    let hash = env
        .deployer()
        .upload_contract_wasm(Bytes::from_slice(&env, M0_RECORD_WASM));

    record.propose_upgrade(&hash);
    let pending = record.pending_upgrade().unwrap();
    assert_eq!(pending.wasm_hash, hash);
    assert_eq!(pending.executable_at_ledger, 1_000 + UPGRADE_DELAY_LEDGERS);

    env.ledger()
        .set_sequence_number(1_000 + UPGRADE_DELAY_LEDGERS - 1);
    assert_eq!(
        record.try_execute_upgrade(),
        Err(Ok(RecordError::UpgradeDelayNotElapsed.into()))
    );

    env.ledger()
        .set_sequence_number(1_000 + UPGRADE_DELAY_LEDGERS);
    record.execute_upgrade();
    // The upgraded (M0) code still serves the stored admin and factory.
    assert_eq!(record.admin(), admin);
    assert!(record.factory().is_some());
}

#[test]
fn cancel_upgrade_clears_the_proposal() {
    let (env, _admin, record, _circle) = setup();
    let hash = BytesN::from_array(&env, &[7; 32]);
    record.propose_upgrade(&hash);

    record.cancel_upgrade();

    assert_eq!(
        env.events().all().filter_by_contract(&record.address),
        std::vec![UpgradeCancelled { wasm_hash: hash }.to_xdr(&env, &record.address)]
    );
    assert_eq!(record.pending_upgrade(), None);
    assert_eq!(
        record.try_cancel_upgrade(),
        Err(Ok(RecordError::UpgradeNotProposed.into()))
    );
    assert_eq!(
        record.try_execute_upgrade(),
        Err(Ok(RecordError::UpgradeNotProposed.into()))
    );
}

#[test]
fn propose_upgrade_requires_the_admin() {
    let env = Env::default();
    let record = deploy(&env, &Address::generate(&env));
    let stranger = Address::generate(&env);
    let hash = BytesN::from_array(&env, &[7; 32]);
    let result = record
        .mock_auths(&[MockAuth {
            address: &stranger,
            invoke: &MockAuthInvoke {
                contract: &record.address,
                fn_name: "propose_upgrade",
                args: (hash.clone(),).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_propose_upgrade(&hash);
    assert_auth_failure(result);
    assert_eq!(record.pending_upgrade(), None);
}
