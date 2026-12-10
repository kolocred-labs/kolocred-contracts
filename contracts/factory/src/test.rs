extern crate std;

use super::*;
use kolocred_circle::{SavingsCircleClient, Status};
use kolocred_record::{SavingsRecord, SavingsRecordClient};
use kolocred_types::{Outcome, DAY_SECS, MAX_MEMBERS};
use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger as _, MockAuth, MockAuthInvoke},
    token::{StellarAssetClient, TokenClient},
    xdr::ScErrorType,
    Bytes, BytesN, Env, Error, Event as _, IntoVal, Vec,
};

/// The circle wasm built by `stellar contract build`, which runs before the
/// tests locally and in CI (see AGENTS.md).
const CIRCLE_WASM: &[u8] =
    include_bytes!("../../../target/wasm32v1-none/release/kolocred_circle.wasm");
/// The factory wasm as built at M0, used as an upgrade target.
const M0_FACTORY_WASM: &[u8] = include_bytes!("../../../testdata/m0_factory.wasm");

struct Setup {
    env: Env,
    admin: Address,
    factory: CircleFactoryClient<'static>,
    record: SavingsRecordClient<'static>,
}

/// A record and a factory wired together as in SPEC.md ("Deployment order"),
/// with every auth mocked.
fn setup() -> Setup {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let record_id = env.register(SavingsRecord, (admin.clone(),));
    let record = SavingsRecordClient::new(&env, &record_id);
    let wasm = env
        .deployer()
        .upload_contract_wasm(Bytes::from_slice(&env, CIRCLE_WASM));
    let factory_id = env.register(CircleFactory, (admin.clone(), wasm, record_id));
    record.set_factory(&factory_id);
    let factory = CircleFactoryClient::new(&env, &factory_id);
    Setup {
        env,
        admin,
        factory,
        record,
    }
}

fn config(env: &Env, members: u32, asset: &Address) -> CircleConfig {
    let mut list = Vec::new(env);
    for _ in 0..members {
        list.push_back(Address::generate(env));
    }
    CircleConfig {
        organizer: list.get_unchecked(0),
        asset: asset.clone(),
        contribution: 10_000_000,
        members: list,
        round_secs: 7 * DAY_SECS,
        grace_secs: DAY_SECS,
    }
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
fn constructor_stores_admin_circle_wasm_and_record() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let record = Address::generate(&env);
    let circle_wasm = BytesN::from_array(&env, &[7; 32]);

    let id = env.register(
        CircleFactory,
        (admin.clone(), circle_wasm.clone(), record.clone()),
    );
    let factory = CircleFactoryClient::new(&env, &id);

    assert_eq!(factory.admin(), admin);
    assert_eq!(factory.circle_wasm(), circle_wasm);
    assert_eq!(factory.record(), record);
    assert_eq!(factory.circle_count(), 0);
}

#[test]
fn create_circle_deploys_a_registered_circle_with_the_rules() {
    let s = setup();
    let asset = Address::generate(&s.env);
    s.factory.allow_asset(&asset);
    let rules = config(&s.env, 5, &asset);

    let id = s.factory.create_circle(&rules);

    assert_eq!(s.env.auths()[0].0, rules.organizer);
    assert_eq!(
        s.env.events().all().filter_by_contract(&s.factory.address),
        std::vec![CircleCreated {
            circle: id.clone(),
            organizer: rules.organizer.clone(),
            members: 5,
            contribution: rules.contribution,
            round_secs: rules.round_secs,
        }
        .to_xdr(&s.env, &s.factory.address)]
    );
    let circle = SavingsCircleClient::new(&s.env, &id);
    assert_eq!(circle.config(), rules);
    assert_eq!(circle.record(), s.record.address);
    assert_eq!(circle.status(), Status::Forming);
    assert!(s.record.is_circle(&id));
    assert_eq!(s.factory.circle_count(), 1);
}

#[test]
fn each_circle_gets_its_own_address() {
    let s = setup();
    let asset = Address::generate(&s.env);
    s.factory.allow_asset(&asset);
    let first = s.factory.create_circle(&config(&s.env, 3, &asset));
    let second = s.factory.create_circle(&config(&s.env, 3, &asset));
    assert_ne!(first, second);
    assert!(s.record.is_circle(&second));
    assert_eq!(s.factory.circle_count(), 2);
}

#[test]
fn create_circle_maps_every_rule_to_its_error() {
    let s = setup();
    let asset = Address::generate(&s.env);
    let cases = [
        (config(&s.env, 2, &asset), FactoryError::TooFewMembers),
        (
            config(&s.env, MAX_MEMBERS + 1, &asset),
            FactoryError::TooManyMembers,
        ),
    ];
    for (rules, error) in cases {
        assert_eq!(s.factory.try_create_circle(&rules), Err(Ok(error.into())));
    }
    let mut duplicate = config(&s.env, 4, &asset);
    duplicate.members.set(3, duplicate.members.get_unchecked(1));
    assert_eq!(
        s.factory.try_create_circle(&duplicate),
        Err(Ok(FactoryError::DuplicateMember.into()))
    );
    let mut zero = config(&s.env, 4, &asset);
    zero.contribution = 0;
    assert_eq!(
        s.factory.try_create_circle(&zero),
        Err(Ok(FactoryError::InvalidAmount.into()))
    );
    let mut schedule = config(&s.env, 4, &asset);
    schedule.grace_secs = schedule.round_secs;
    assert_eq!(
        s.factory.try_create_circle(&schedule),
        Err(Ok(FactoryError::InvalidSchedule.into()))
    );
    assert_eq!(s.factory.circle_count(), 0);
}

#[test]
fn create_circle_needs_the_organizer_to_sign() {
    let s = setup();
    let rules = config(&s.env, 3, &Address::generate(&s.env));
    let result = s
        .factory
        .mock_auths(&[MockAuth {
            address: &s.admin,
            invoke: &MockAuthInvoke {
                contract: &s.factory.address,
                fn_name: "create_circle",
                args: (rules.clone(),).into_val(&s.env),
                sub_invokes: &[],
            },
        }])
        .try_create_circle(&rules);
    assert_auth_failure(result);
    assert_eq!(s.factory.circle_count(), 0);
}

#[test]
fn a_circle_created_by_the_factory_writes_the_record_end_to_end() {
    let s = setup();
    let sac = s
        .env
        .register_stellar_asset_contract_v2(Address::generate(&s.env));
    let token = TokenClient::new(&s.env, &sac.address());
    s.factory.allow_asset(&sac.address());
    let rules = config(&s.env, 3, &sac.address());
    for member in rules.members.iter() {
        StellarAssetClient::new(&s.env, &sac.address()).mint(&member, &100_000_000);
    }
    let circle = SavingsCircleClient::new(&s.env, &s.factory.create_circle(&rules));

    s.env.ledger().set_timestamp(1_000);
    for member in rules.members.iter() {
        circle.join(&member);
    }
    circle.start();
    for round in 1..=3u32 {
        s.env
            .ledger()
            .set_timestamp(1_000 + u64::from(round) * rules.round_secs - 60);
        for member in rules.members.iter() {
            circle.contribute(&member);
        }
        s.env
            .ledger()
            .set_timestamp(1_000 + u64::from(round) * rules.round_secs + rules.grace_secs + 1);
        circle.close_round();
    }
    for member in rules.members.iter() {
        circle.withdraw(&member);
        let summary = s.record.summary(&member);
        assert_eq!((summary.on_time, summary.circles_completed), (3, 1));
        assert_eq!(token.balance(&member), 100_000_000);
    }
    assert_eq!(
        s.record
            .outcome(&circle.address, &rules.members.get_unchecked(2), &3),
        Some(Outcome::OnTime)
    );
}

#[test]
fn set_circle_wasm_applies_to_new_circles_only_and_needs_the_admin() {
    let s = setup();
    let hash = BytesN::from_array(&s.env, &[9; 32]);
    s.factory.set_circle_wasm(&hash);
    assert_eq!(s.env.auths()[0].0, s.admin);
    assert_eq!(s.factory.circle_wasm(), hash);

    let stranger = Address::generate(&s.env);
    let result = s
        .factory
        .mock_auths(&[MockAuth {
            address: &stranger,
            invoke: &MockAuthInvoke {
                contract: &s.factory.address,
                fn_name: "set_circle_wasm",
                args: (BytesN::from_array(&s.env, &[1; 32]),).into_val(&s.env),
                sub_invokes: &[],
            },
        }])
        .try_set_circle_wasm(&BytesN::from_array(&s.env, &[1; 32]));
    assert_auth_failure(result);
    assert_eq!(s.factory.circle_wasm(), hash);
}

#[test]
fn transfer_admin_needs_both_admins_and_moves_the_role() {
    let s = setup();
    let new_admin = Address::generate(&s.env);

    s.factory.transfer_admin(&new_admin);

    let signers: std::vec::Vec<Address> = s.env.auths().into_iter().map(|auth| auth.0).collect();
    assert!(signers.contains(&s.admin) && signers.contains(&new_admin));
    assert_eq!(s.factory.admin(), new_admin);
}

#[test]
fn an_upgrade_runs_only_after_its_delay() {
    let s = setup();
    s.env.ledger().set_sequence_number(1_000);
    let hash = s
        .env
        .deployer()
        .upload_contract_wasm(Bytes::from_slice(&s.env, M0_FACTORY_WASM));

    s.factory.propose_upgrade(&hash);
    let pending = s.factory.pending_upgrade().unwrap();
    assert_eq!(pending.executable_at_ledger, 1_000 + UPGRADE_DELAY_LEDGERS);

    s.env
        .ledger()
        .set_sequence_number(1_000 + UPGRADE_DELAY_LEDGERS - 1);
    assert_eq!(
        s.factory.try_execute_upgrade(),
        Err(Ok(FactoryError::UpgradeDelayNotElapsed.into()))
    );

    s.env
        .ledger()
        .set_sequence_number(1_000 + UPGRADE_DELAY_LEDGERS);
    s.factory.execute_upgrade();
    // The upgraded (M0) code still serves the stored state.
    assert_eq!(s.factory.admin(), s.admin);
    assert_eq!(s.factory.record(), s.record.address);
}

#[test]
fn cancel_upgrade_clears_the_proposal() {
    let s = setup();
    let hash = BytesN::from_array(&s.env, &[7; 32]);
    s.factory.propose_upgrade(&hash);

    s.factory.cancel_upgrade();

    assert_eq!(
        s.env.events().all().filter_by_contract(&s.factory.address),
        std::vec![UpgradeCancelled { wasm_hash: hash }.to_xdr(&s.env, &s.factory.address)]
    );
    assert_eq!(s.factory.pending_upgrade(), None);
    assert_eq!(
        s.factory.try_cancel_upgrade(),
        Err(Ok(FactoryError::UpgradeNotProposed.into()))
    );
    assert_eq!(
        s.factory.try_execute_upgrade(),
        Err(Ok(FactoryError::UpgradeNotProposed.into()))
    );
}

#[test]
fn propose_upgrade_requires_the_admin() {
    let s = setup();
    let stranger = Address::generate(&s.env);
    let hash = BytesN::from_array(&s.env, &[7; 32]);
    let result = s
        .factory
        .mock_auths(&[MockAuth {
            address: &stranger,
            invoke: &MockAuthInvoke {
                contract: &s.factory.address,
                fn_name: "propose_upgrade",
                args: (hash.clone(),).into_val(&s.env),
                sub_invokes: &[],
            },
        }])
        .try_propose_upgrade(&hash);
    assert_auth_failure(result);
    assert_eq!(s.factory.pending_upgrade(), None);
}

#[test]
fn create_circle_refuses_unlisted_asset() {
    let s = setup();
    let unlisted = Address::generate(&s.env);
    assert!(!s.factory.is_asset_allowed(&unlisted));
    let rules = config(&s.env, 3, &unlisted);
    assert_eq!(
        s.factory.try_create_circle(&rules),
        Err(Ok(FactoryError::AssetNotAllowed.into()))
    );
    assert_eq!(s.factory.circle_count(), 0);
}

#[test]
fn allow_and_disallow_asset_require_admin_and_emit_events() {
    let s = setup();
    let asset = Address::generate(&s.env);

    s.factory.allow_asset(&asset);
    assert_eq!(s.env.auths()[0].0, s.admin);
    assert_eq!(
        s.env.events().all().filter_by_contract(&s.factory.address),
        std::vec![AssetAllowed {
            asset: asset.clone()
        }
        .to_xdr(&s.env, &s.factory.address)]
    );
    assert!(s.factory.is_asset_allowed(&asset));

    s.factory.disallow_asset(&asset);
    assert_eq!(s.env.auths()[0].0, s.admin);
    assert_eq!(
        s.env.events().all().filter_by_contract(&s.factory.address),
        std::vec![AssetDisallowed {
            asset: asset.clone()
        }
        .to_xdr(&s.env, &s.factory.address)]
    );
    assert!(!s.factory.is_asset_allowed(&asset));

    let stranger = Address::generate(&s.env);
    let allow_res = s
        .factory
        .mock_auths(&[MockAuth {
            address: &stranger,
            invoke: &MockAuthInvoke {
                contract: &s.factory.address,
                fn_name: "allow_asset",
                args: (asset.clone(),).into_val(&s.env),
                sub_invokes: &[],
            },
        }])
        .try_allow_asset(&asset);
    assert_auth_failure(allow_res);
    assert!(!s.factory.is_asset_allowed(&asset));

    s.factory.allow_asset(&asset);
    let disallow_res = s
        .factory
        .mock_auths(&[MockAuth {
            address: &stranger,
            invoke: &MockAuthInvoke {
                contract: &s.factory.address,
                fn_name: "disallow_asset",
                args: (asset.clone(),).into_val(&s.env),
                sub_invokes: &[],
            },
        }])
        .try_disallow_asset(&asset);
    assert_auth_failure(disallow_res);
    assert!(s.factory.is_asset_allowed(&asset));
}

#[test]
fn disallowing_asset_does_not_affect_existing_circles() {
    let s = setup();
    let sac = s
        .env
        .register_stellar_asset_contract_v2(Address::generate(&s.env));
    let asset = sac.address();
    s.factory.allow_asset(&asset);

    let rules = config(&s.env, 3, &asset);
    for member in rules.members.iter() {
        StellarAssetClient::new(&s.env, &asset).mint(&member, &100_000_000);
    }
    let circle_id = s.factory.create_circle(&rules);

    // Disallow the asset: new circles fail, but the existing circle still runs.
    s.factory.disallow_asset(&asset);
    assert_eq!(
        s.factory.try_create_circle(&config(&s.env, 3, &asset)),
        Err(Ok(FactoryError::AssetNotAllowed.into()))
    );

    let circle = SavingsCircleClient::new(&s.env, &circle_id);
    for member in rules.members.iter() {
        circle.join(&member);
    }
    circle.start();
    assert_eq!(circle.status(), Status::Active);
}
