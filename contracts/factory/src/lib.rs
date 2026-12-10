//! The factory: checks a circle's rules, deploys the circle from the installed
//! wasm, and registers it with the savings record in the same transaction, so
//! only circles it created can ever write to the record.
//!
//! See `SPEC.md`, section "`factory` contract".
#![no_std]

use kolocred_types::{
    validate_config, CircleConfig, ConfigIssue, PendingUpgrade, RecordClient, INSTANCE_EXTEND_TO,
    INSTANCE_THRESHOLD, UPGRADE_DELAY_LEDGERS,
};
use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, panic_with_error, Address,
    BytesN, ContractExecutable, Env,
};

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    CircleWasm,
    Record,
    CircleCount,
    PendingUpgrade,
    PendingCircleWasm,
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

impl From<ConfigIssue> for FactoryError {
    fn from(issue: ConfigIssue) -> Self {
        match issue {
            ConfigIssue::TooFewMembers => FactoryError::TooFewMembers,
            ConfigIssue::TooManyMembers => FactoryError::TooManyMembers,
            ConfigIssue::DuplicateMember => FactoryError::DuplicateMember,
            ConfigIssue::InvalidAmount => FactoryError::InvalidAmount,
            ConfigIssue::InvalidSchedule => FactoryError::InvalidSchedule,
        }
    }
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CircleCreated {
    #[topic]
    pub circle: Address,
    #[topic]
    pub organizer: Address,
    pub members: u32,
    pub contribution: i128,
    pub round_secs: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CircleWasmProposed {
    #[topic]
    pub circle_wasm: BytesN<32>,
    pub executable_at_ledger: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CircleWasmSet {
    #[topic]
    pub circle_wasm: BytesN<32>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CircleWasmCancelled {
    #[topic]
    pub circle_wasm: BytesN<32>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminTransferred {
    #[topic]
    pub new_admin: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UpgradeProposed {
    #[topic]
    pub wasm_hash: BytesN<32>,
    pub executable_at_ledger: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UpgradeExecuted {
    #[topic]
    pub wasm_hash: BytesN<32>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UpgradeCancelled {
    #[topic]
    pub wasm_hash: BytesN<32>,
}

#[contract]
pub struct CircleFactory;

fn bump_instance(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_THRESHOLD, INSTANCE_EXTEND_TO);
}

fn get<V: soroban_sdk::TryFromVal<Env, soroban_sdk::Val>>(env: &Env, key: &DataKey) -> V {
    env.storage()
        .instance()
        .get(key)
        .expect("set by the constructor")
}

fn admin(env: &Env) -> Address {
    get(env, &DataKey::Admin)
}

fn pending(env: &Env) -> PendingUpgrade {
    match env.storage().instance().get(&DataKey::PendingUpgrade) {
        Some(pending) => pending,
        None => panic_with_error!(env, FactoryError::UpgradeNotProposed),
    }
}

fn pending_circle_wasm(env: &Env) -> PendingUpgrade {
    match env.storage().instance().get(&DataKey::PendingCircleWasm) {
        Some(pending) => pending,
        None => panic_with_error!(env, FactoryError::UpgradeNotProposed),
    }
}

/// The deployment salt for the `count`-th circle: the count, big-endian, in
/// the last four bytes.
fn salt(env: &Env, count: u32) -> BytesN<32> {
    let mut bytes = [0u8; 32];
    bytes[28..].copy_from_slice(&count.to_be_bytes());
    BytesN::from_array(env, &bytes)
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

    /// Checks `config`, deploys a circle with it and registers the circle
    /// with the record, all in one transaction. Signed by the organizer.
    pub fn create_circle(env: Env, config: CircleConfig) -> Address {
        config.organizer.require_auth();
        if let Err(issue) = validate_config(&config) {
            panic_with_error!(&env, FactoryError::from(issue));
        }
        let count: u32 = get(&env, &DataKey::CircleCount);
        let wasm: BytesN<32> = get(&env, &DataKey::CircleWasm);
        let record: Address = get(&env, &DataKey::Record);

        let circle = env
            .deployer()
            .with_current_contract(salt(&env, count))
            .deploy_contract(
                ContractExecutable::Wasm(wasm),
                (config.clone(), record.clone()),
            );
        RecordClient::new(&env, &record).register_circle(&circle);

        env.storage()
            .instance()
            .set(&DataKey::CircleCount, &(count + 1));
        bump_instance(&env);
        CircleCreated {
            circle: circle.clone(),
            organizer: config.organizer,
            members: config.members.len(),
            contribution: config.contribution,
            round_secs: config.round_secs,
        }
        .publish(&env);
        circle
    }

    /// Proposes a new circle wasm to take effect after `UPGRADE_DELAY_LEDGERS`.
    /// A new proposal replaces a pending one and restarts the delay.
    pub fn propose_circle_wasm(env: Env, circle_wasm: BytesN<32>) {
        admin(&env).require_auth();
        let executable_at_ledger = env
            .ledger()
            .sequence()
            .saturating_add(UPGRADE_DELAY_LEDGERS);
        env.storage().instance().set(
            &DataKey::PendingCircleWasm,
            &PendingUpgrade {
                wasm_hash: circle_wasm.clone(),
                executable_at_ledger,
            },
        );
        bump_instance(&env);
        CircleWasmProposed {
            circle_wasm,
            executable_at_ledger,
        }
        .publish(&env);
    }

    /// Activates the pending circle wasm once its delay has passed. Circles
    /// already created keep their code; only new circles use the new hash.
    pub fn execute_circle_wasm(env: Env) {
        admin(&env).require_auth();
        let pending = pending_circle_wasm(&env);
        if env.ledger().sequence() < pending.executable_at_ledger {
            panic_with_error!(&env, FactoryError::UpgradeDelayNotElapsed);
        }
        env.storage().instance().remove(&DataKey::PendingCircleWasm);
        env.storage()
            .instance()
            .set(&DataKey::CircleWasm, &pending.wasm_hash);
        bump_instance(&env);
        CircleWasmSet {
            circle_wasm: pending.wasm_hash,
        }
        .publish(&env);
    }

    /// Withdraws the pending circle wasm proposal.
    pub fn cancel_circle_wasm(env: Env) {
        admin(&env).require_auth();
        let pending = pending_circle_wasm(&env);
        env.storage().instance().remove(&DataKey::PendingCircleWasm);
        bump_instance(&env);
        CircleWasmCancelled {
            circle_wasm: pending.wasm_hash,
        }
        .publish(&env);
    }

    /// Returns the pending circle wasm proposal, if any.
    pub fn pending_circle_wasm(env: Env) -> Option<PendingUpgrade> {
        env.storage().instance().get(&DataKey::PendingCircleWasm)
    }

    pub fn admin(env: Env) -> Address {
        admin(&env)
    }

    pub fn circle_wasm(env: Env) -> BytesN<32> {
        get(&env, &DataKey::CircleWasm)
    }

    pub fn record(env: Env) -> Address {
        get(&env, &DataKey::Record)
    }

    /// Circles created so far; also the salt of the next deployment.
    pub fn circle_count(env: Env) -> u32 {
        get(&env, &DataKey::CircleCount)
    }

    /// Hands the admin role to `new_admin`; both must sign.
    pub fn transfer_admin(env: Env, new_admin: Address) {
        admin(&env).require_auth();
        new_admin.require_auth();
        env.storage().instance().set(&DataKey::Admin, &new_admin);
        bump_instance(&env);
        AdminTransferred { new_admin }.publish(&env);
    }

    /// Proposes installing `wasm_hash` after `UPGRADE_DELAY_LEDGERS`. A new
    /// proposal replaces a pending one and restarts the delay.
    pub fn propose_upgrade(env: Env, wasm_hash: BytesN<32>) {
        admin(&env).require_auth();
        let executable_at_ledger = env
            .ledger()
            .sequence()
            .saturating_add(UPGRADE_DELAY_LEDGERS);
        env.storage().instance().set(
            &DataKey::PendingUpgrade,
            &PendingUpgrade {
                wasm_hash: wasm_hash.clone(),
                executable_at_ledger,
            },
        );
        bump_instance(&env);
        UpgradeProposed {
            wasm_hash,
            executable_at_ledger,
        }
        .publish(&env);
    }

    /// Installs the pending upgrade once its delay has passed.
    pub fn execute_upgrade(env: Env) {
        admin(&env).require_auth();
        let pending = pending(&env);
        if env.ledger().sequence() < pending.executable_at_ledger {
            panic_with_error!(&env, FactoryError::UpgradeDelayNotElapsed);
        }
        env.storage().instance().remove(&DataKey::PendingUpgrade);
        bump_instance(&env);
        UpgradeExecuted {
            wasm_hash: pending.wasm_hash.clone(),
        }
        .publish(&env);
        env.deployer()
            .update_current_contract(ContractExecutable::Wasm(pending.wasm_hash));
    }

    /// Withdraws the pending upgrade.
    pub fn cancel_upgrade(env: Env) {
        admin(&env).require_auth();
        let pending = pending(&env);
        env.storage().instance().remove(&DataKey::PendingUpgrade);
        bump_instance(&env);
        UpgradeCancelled {
            wasm_hash: pending.wasm_hash,
        }
        .publish(&env);
    }

    pub fn pending_upgrade(env: Env) -> Option<PendingUpgrade> {
        env.storage().instance().get(&DataKey::PendingUpgrade)
    }
}

#[cfg(test)]
mod test;
