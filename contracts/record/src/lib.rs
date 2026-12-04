//! The savings record: an append-only history of every member's contributions,
//! written only by circles the factory deployed. Lenders rely on it, so no
//! function edits or deletes an entry, the admin's included.
//!
//! See `SPEC.md`, section "`record` contract".
#![no_std]

use kolocred_types::{INSTANCE_EXTEND_TO, INSTANCE_THRESHOLD};
use soroban_sdk::{contract, contracterror, contractimpl, contracttype, Address, Env};

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    Factory,
}

/// Errors of the record contract. Codes are fixed: append, never renumber.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum RecordError {
    FactoryAlreadySet = 1,
    FactoryNotSet = 2,
    CircleExists = 3,
    NotCircle = 4,
    AlreadyLogged = 5,
    UpgradeNotProposed = 6,
    UpgradeDelayNotElapsed = 7,
}

#[contract]
pub struct SavingsRecord;

fn bump_instance(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_THRESHOLD, INSTANCE_EXTEND_TO);
}

#[contractimpl]
impl SavingsRecord {
    /// Creates the record. The factory is set once afterwards with
    /// `set_factory` (M1), because the factory needs this address first.
    pub fn __constructor(env: Env, admin: Address) {
        env.storage().instance().set(&DataKey::Admin, &admin);
        bump_instance(&env);
    }

    pub fn admin(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .expect("set by the constructor")
    }

    /// The factory whose circles may write, once it is set.
    pub fn factory(env: Env) -> Option<Address> {
        env.storage().instance().get(&DataKey::Factory)
    }
}

#[cfg(test)]
mod test;
