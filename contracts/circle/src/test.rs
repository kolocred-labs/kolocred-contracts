extern crate std;

use super::*;
use kolocred_types::DAY_SECS;
use soroban_sdk::{testutils::Address as _, Env, Vec};

fn config(env: &Env, members: u32) -> CircleConfig {
    let mut list = Vec::new(env);
    for _ in 0..members {
        list.push_back(Address::generate(env));
    }
    CircleConfig {
        organizer: Address::generate(env),
        asset: Address::generate(env),
        contribution: 50_000_000,
        members: list,
        round_secs: 7 * DAY_SECS,
        grace_secs: 2 * DAY_SECS,
    }
}

#[test]
fn constructor_stores_the_rules_and_starts_forming() {
    let env = Env::default();
    let rules = config(&env, 5);
    let record = Address::generate(&env);

    let id = env.register(SavingsCircle, (rules.clone(), record.clone()));
    let circle = SavingsCircleClient::new(&env, &id);

    assert_eq!(circle.config(), rules);
    assert_eq!(circle.record(), record);
    assert_eq!(circle.status(), Status::Forming);
    assert_eq!(circle.round(), 0);
}

#[test]
#[should_panic(expected = "Error(Contract, #1)")]
fn constructor_refuses_rules_outside_the_limits() {
    let env = Env::default();
    let rules = config(&env, 2);
    env.register(SavingsCircle, (rules, Address::generate(&env)));
}

#[test]
#[should_panic(expected = "Error(Contract, #1)")]
fn constructor_refuses_a_grace_period_as_long_as_a_round() {
    let env = Env::default();
    let mut rules = config(&env, 5);
    rules.grace_secs = rules.round_secs;
    env.register(SavingsCircle, (rules, Address::generate(&env)));
}
