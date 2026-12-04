//! One savings circle. Members post collateral equal to one contribution, pay
//! each round, and one member receives the pot each round in a fixed order.
//! A circle has no admin and no upgrade: its rules are fixed at creation.
//!
//! See `SPEC.md`, section "`circle` contract".
#![no_std]

use kolocred_types::{validate_config, CircleConfig, INSTANCE_EXTEND_TO, INSTANCE_THRESHOLD};
use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, panic_with_error, Address, Env,
};

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Config,
    Record,
    Status,
    Round,
}

/// Where a circle is in its life.
#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    /// Waiting for every member to join.
    Forming,
    /// Started; rounds are running.
    Active,
    /// Every round is closed; members can withdraw.
    Finished,
}

/// Errors of the circle contract. Codes are fixed: append, never renumber.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum CircleError {
    InvalidConfig = 1,
    NotInvited = 2,
    AlreadyJoined = 3,
    AlreadyStarted = 4,
    NotAllJoined = 5,
    NotMember = 6,
    NotStarted = 7,
    AlreadyPaidThisRound = 8,
    RoundClosed = 9,
    RoundNotOver = 10,
    CircleFinished = 11,
    CircleNotFinished = 12,
    NothingToWithdraw = 13,
}

#[contract]
pub struct SavingsCircle;

fn bump_instance(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_THRESHOLD, INSTANCE_EXTEND_TO);
}

#[contractimpl]
impl SavingsCircle {
    /// Creates a circle with fixed rules. The factory validates `config`
    /// first; checking again here means no circle can exist with rules
    /// outside the limits, however it was deployed.
    pub fn __constructor(env: Env, config: CircleConfig, record: Address) {
        if validate_config(&config).is_err() {
            panic_with_error!(&env, CircleError::InvalidConfig);
        }
        let storage = env.storage().instance();
        storage.set(&DataKey::Config, &config);
        storage.set(&DataKey::Record, &record);
        storage.set(&DataKey::Status, &Status::Forming);
        storage.set(&DataKey::Round, &0u32);
        bump_instance(&env);
    }

    pub fn config(env: Env) -> CircleConfig {
        env.storage()
            .instance()
            .get(&DataKey::Config)
            .expect("set by the constructor")
    }

    pub fn record(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&DataKey::Record)
            .expect("set by the constructor")
    }

    pub fn status(env: Env) -> Status {
        env.storage()
            .instance()
            .get(&DataKey::Status)
            .expect("set by the constructor")
    }

    /// The open round, numbered from 1; 0 before the circle starts.
    pub fn round(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::Round)
            .expect("set by the constructor")
    }
}

#[cfg(test)]
mod test;
