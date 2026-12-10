//! The savings record: an append-only history of every member's contributions,
//! written only by circles the factory deployed. Lenders rely on it, so no
//! function edits or deletes an entry, the admin's included.
//!
//! See `SPEC.md`, section "`record` contract".
#![no_std]

use kolocred_types::{
    Outcome, PendingUpgrade, INSTANCE_EXTEND_TO, INSTANCE_THRESHOLD, PERSISTENT_EXTEND_TO,
    PERSISTENT_THRESHOLD, UPGRADE_DELAY_LEDGERS,
};
use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, panic_with_error, Address,
    BytesN, ContractExecutable, Env, Vec,
};

/// Number of circle addresses stored per persistent page in `MemberCirclePage`.
pub const CIRCLE_PAGE_SIZE: u32 = 20;

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    Factory,
    PendingUpgrade,
    Circle(Address),
    Logged(Address, Address, u32),
    Finished(Address, Address),
    Summary(Address),
    CircleEntry(Address, Address),
    MemberCircleCount(Address),
    MemberCirclePage(Address, u32),
}

/// A member's record across every circle.
#[contracttype]
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Summary {
    pub on_time: u32,
    pub late: u32,
    pub missed: u32,
    /// Total contributed on time or late, in the asset's smallest unit.
    pub saved: i128,
    pub circles_completed: u32,
    pub circles_defaulted: u32,
}

/// Metadata for one finished circle a member participated in.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CircleEntry {
    pub circle: Address,
    /// Total members in the circle.
    pub members: u32,
    /// Per-round contribution in the asset's smallest unit.
    pub contribution: i128,
    /// Stellar Asset Contract address of the circle's asset.
    pub asset: Address,
    /// True if the member ever had debt in this circle.
    pub defaulted: bool,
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

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FactorySet {
    #[topic]
    pub factory: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CircleRegistered {
    #[topic]
    pub circle: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Logged {
    #[topic]
    pub member: Address,
    #[topic]
    pub circle: Address,
    pub round: u32,
    pub outcome: Outcome,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Finished {
    #[topic]
    pub member: Address,
    #[topic]
    pub circle: Address,
    pub defaulted: bool,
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
pub struct SavingsRecord;

fn bump_instance(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_THRESHOLD, INSTANCE_EXTEND_TO);
}

fn admin(env: &Env) -> Address {
    env.storage()
        .instance()
        .get(&DataKey::Admin)
        .expect("set by the constructor")
}

fn get_persistent<V: soroban_sdk::TryFromVal<Env, soroban_sdk::Val>>(
    env: &Env,
    key: &DataKey,
) -> Option<V> {
    let value = env.storage().persistent().get(key);
    if value.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(key, PERSISTENT_THRESHOLD, PERSISTENT_EXTEND_TO);
    }
    value
}

fn set_persistent<V: soroban_sdk::IntoVal<Env, soroban_sdk::Val>>(
    env: &Env,
    key: &DataKey,
    value: &V,
) {
    env.storage().persistent().set(key, value);
    env.storage()
        .persistent()
        .extend_ttl(key, PERSISTENT_THRESHOLD, PERSISTENT_EXTEND_TO);
}

/// Checks that `circle` signed this call and that the factory registered it.
fn require_circle(env: &Env, circle: &Address) {
    circle.require_auth();
    if get_persistent::<bool>(env, &DataKey::Circle(circle.clone())).is_none() {
        panic_with_error!(env, RecordError::NotCircle);
    }
}

fn summary_of(env: &Env, member: &Address) -> Summary {
    get_persistent(env, &DataKey::Summary(member.clone())).unwrap_or_default()
}

fn pending(env: &Env) -> PendingUpgrade {
    match env.storage().instance().get(&DataKey::PendingUpgrade) {
        Some(pending) => pending,
        None => panic_with_error!(env, RecordError::UpgradeNotProposed),
    }
}

#[contractimpl]
impl SavingsRecord {
    /// Creates the record. The factory is set once afterwards with
    /// `set_factory`, because the factory needs this address first.
    pub fn __constructor(env: Env, admin: Address) {
        env.storage().instance().set(&DataKey::Admin, &admin);
        bump_instance(&env);
    }

    pub fn admin(env: Env) -> Address {
        admin(&env)
    }

    /// The factory whose circles may write, once it is set.
    pub fn factory(env: Env) -> Option<Address> {
        env.storage().instance().get(&DataKey::Factory)
    }

    /// Sets the factory. Runs once; the factory can never be changed.
    pub fn set_factory(env: Env, factory: Address) {
        admin(&env).require_auth();
        if env.storage().instance().has(&DataKey::Factory) {
            panic_with_error!(&env, RecordError::FactoryAlreadySet);
        }
        env.storage().instance().set(&DataKey::Factory, &factory);
        bump_instance(&env);
        FactorySet { factory }.publish(&env);
    }

    /// Lets `circle` write to the record. Only the factory contract can
    /// authorize this, in the transaction that deploys the circle.
    pub fn register_circle(env: Env, circle: Address) {
        let factory: Address = match env.storage().instance().get(&DataKey::Factory) {
            Some(factory) => factory,
            None => panic_with_error!(&env, RecordError::FactoryNotSet),
        };
        factory.require_auth();
        let key = DataKey::Circle(circle.clone());
        if env.storage().persistent().has(&key) {
            panic_with_error!(&env, RecordError::CircleExists);
        }
        set_persistent(&env, &key, &true);
        bump_instance(&env);
        CircleRegistered { circle }.publish(&env);
    }

    /// Records how `member`'s contribution for `round` of `circle` ended.
    /// `amount` is what the member paid; 0 for a missed round.
    pub fn log(
        env: Env,
        circle: Address,
        member: Address,
        round: u32,
        outcome: Outcome,
        amount: i128,
    ) {
        require_circle(&env, &circle);
        let key = DataKey::Logged(circle.clone(), member.clone(), round);
        if env.storage().persistent().has(&key) {
            panic_with_error!(&env, RecordError::AlreadyLogged);
        }
        set_persistent(&env, &key, &outcome);

        let mut summary = summary_of(&env, &member);
        match outcome {
            Outcome::OnTime => summary.on_time = summary.on_time.saturating_add(1),
            Outcome::Late => summary.late = summary.late.saturating_add(1),
            Outcome::Missed => summary.missed = summary.missed.saturating_add(1),
        }
        if outcome != Outcome::Missed {
            summary.saved = summary.saved.saturating_add(amount);
        }
        set_persistent(&env, &DataKey::Summary(member.clone()), &summary);
        bump_instance(&env);
        Logged {
            member,
            circle,
            round,
            outcome,
            amount,
        }
        .publish(&env);
    }

    /// Records that `member` completed `circle`, or defaulted in it, together
    /// with the circle's size, contribution, and asset.
    pub fn log_finish(
        env: Env,
        circle: Address,
        member: Address,
        members: u32,
        contribution: i128,
        asset: Address,
        defaulted: bool,
    ) {
        require_circle(&env, &circle);
        let key = DataKey::Finished(circle.clone(), member.clone());
        if env.storage().persistent().has(&key) {
            panic_with_error!(&env, RecordError::AlreadyLogged);
        }
        set_persistent(&env, &key, &defaulted);

        let entry = CircleEntry {
            circle: circle.clone(),
            members,
            contribution,
            asset,
            defaulted,
        };
        set_persistent(
            &env,
            &DataKey::CircleEntry(circle.clone(), member.clone()),
            &entry,
        );

        let count_key = DataKey::MemberCircleCount(member.clone());
        let count: u32 = get_persistent(&env, &count_key).unwrap_or(0);
        let page_idx = count / CIRCLE_PAGE_SIZE;
        let page_key = DataKey::MemberCirclePage(member.clone(), page_idx);
        let mut page: Vec<Address> =
            get_persistent(&env, &page_key).unwrap_or_else(|| Vec::new(&env));
        page.push_back(circle.clone());
        set_persistent(&env, &page_key, &page);
        set_persistent(&env, &count_key, &count.saturating_add(1));

        let mut summary = summary_of(&env, &member);
        if defaulted {
            summary.circles_defaulted = summary.circles_defaulted.saturating_add(1);
        } else {
            summary.circles_completed = summary.circles_completed.saturating_add(1);
        }
        set_persistent(&env, &DataKey::Summary(member.clone()), &summary);
        bump_instance(&env);
        Finished {
            member,
            circle,
            defaulted,
        }
        .publish(&env);
    }

    /// `member`'s record across every circle; all zero for a new member.
    pub fn summary(env: Env, member: Address) -> Summary {
        summary_of(&env, &member)
    }

    /// Returns up to `limit` (clamped to `CIRCLE_PAGE_SIZE`) finished circle
    /// addresses for `member` starting at zero-based index `start`. Aligned
    /// page reads (`start % CIRCLE_PAGE_SIZE == 0`) perform one persistent read.
    pub fn circles(env: Env, member: Address, start: u32, limit: u32) -> Vec<Address> {
        let mut out = Vec::new(&env);
        let capped = limit.min(CIRCLE_PAGE_SIZE);
        if capped == 0 {
            return out;
        }
        let page_idx = start / CIRCLE_PAGE_SIZE;
        let offset = start % CIRCLE_PAGE_SIZE;
        if let Some(page) = get_persistent::<Vec<Address>>(
            &env,
            &DataKey::MemberCirclePage(member.clone(), page_idx),
        ) {
            let mut i = offset;
            while i < page.len() && out.len() < capped {
                out.push_back(page.get_unchecked(i));
                i += 1;
            }
            if out.len() < capped && page.len() == CIRCLE_PAGE_SIZE {
                if let Some(next_page) = get_persistent::<Vec<Address>>(
                    &env,
                    &DataKey::MemberCirclePage(member, page_idx + 1),
                ) {
                    let mut j = 0u32;
                    while j < next_page.len() && out.len() < capped {
                        out.push_back(next_page.get_unchecked(j));
                        j += 1;
                    }
                }
            }
        }
        out
    }

    /// Returns the recorded `CircleEntry` for `(circle, member)` once finished.
    pub fn circle_entry(env: Env, circle: Address, member: Address) -> Option<CircleEntry> {
        get_persistent(&env, &DataKey::CircleEntry(circle, member))
    }

    pub fn is_circle(env: Env, circle: Address) -> bool {
        get_persistent::<bool>(&env, &DataKey::Circle(circle)).is_some()
    }

    /// How `member`'s contribution for `round` of `circle` ended, once logged.
    pub fn outcome(env: Env, circle: Address, member: Address, round: u32) -> Option<Outcome> {
        get_persistent(&env, &DataKey::Logged(circle, member, round))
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
            panic_with_error!(&env, RecordError::UpgradeDelayNotElapsed);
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
