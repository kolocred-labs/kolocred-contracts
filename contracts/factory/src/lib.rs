//! The factory: checks a circle's rules, deploys the circle from the installed
//! wasm, and registers it with the savings record in the same transaction, so
//! only circles it created can ever write to the record.
//!
//! See `SPEC.md`, section "`factory` contract".
#![no_std]

use kolocred_types::{INSTANCE_EXTEND_TO, INSTANCE_THRESHOLD};
use soroban_sdk::{contract, contracterror, contractimpl, contracttype, Address, BytesN, Env};

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    CircleWasm,
    Record,
    CircleCount,
}

/// Errors of the factory contract. Codes are fixed: append, never renumber.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum FactoryError {
    TooFewMembers = 1,
    TooManyMembers = 2,
    DuplicateMember = 3,
    InvalidAmount = 4,
    InvalidSchedule = 5,
    UpgradeNotProposed = 6,
    UpgradeDelayNotElapsed = 7,
}

#[contract]
pub struct CircleFactory;

fn bump_instance(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_THRESHOLD, INSTANCE_EXTEND_TO);
}

#[contractimpl]
impl CircleFactory {
    /// Creates the factory with the hash of the installed `circle` wasm and
    /// the address of the `record` contract.
    pub fn __constructor(env: Env, admin: Address, circle_wasm: BytesN<32>, record: Address) {
        let storage = env.storage().instance();
        storage.set(&DataKey::Admin, &admin);
        storage.set(&DataKey::CircleWasm, &circle_wasm);
        storage.set(&DataKey::Record, &record);
        storage.set(&DataKey::CircleCount, &0u32);
        bump_instance(&env);
    }

    pub fn admin(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .expect("set by the constructor")
    }

    pub fn circle_wasm(env: Env) -> BytesN<32> {
        env.storage()
            .instance()
            .get(&DataKey::CircleWasm)
            .expect("set by the constructor")
    }

    pub fn record(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&DataKey::Record)
            .expect("set by the constructor")
    }

    /// Circles created so far; also the salt of the next deployment.
    pub fn circle_count(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::CircleCount)
            .expect("set by the constructor")
    }
}

#[cfg(test)]
mod test;
