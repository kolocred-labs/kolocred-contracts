//! One savings circle. Members post collateral equal to one contribution, pay
//! each round, and one member receives the pot each round in a fixed order.
//! A circle has no admin and no upgrade: its rules are fixed at creation.
//!
//! See `SPEC.md`, section "`circle` contract".
#![no_std]

use kolocred_types::{
    validate_config, CircleConfig, Outcome, RecordClient, INSTANCE_EXTEND_TO, INSTANCE_THRESHOLD,
    PERSISTENT_EXTEND_TO, PERSISTENT_THRESHOLD,
};
use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, panic_with_error, token,
    Address, Env, Map, Vec,
};

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Config,
    Record,
    Status,
    CreatedAt,
    StartedAt,
    Round,
    Pot,
    Recovered,
    JoinedCount,
    Members,
    Paid(Address, u32),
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
    /// Cancelled before starting; joined members can withdraw their collateral.
    Cancelled,
}

/// One member's money in the circle. See `SPEC.md` ("`circle` contract").
#[contracttype]
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MemberState {
    /// Left of the member's collateral.
    pub collateral: i128,
    /// Missed contributions that collateral did not cover.
    pub debt: i128,
    /// How much less than a full pot the member received.
    pub shortfall: i128,
    /// Set when the circle finishes; paid out by `withdraw`.
    pub claimable: i128,
    /// True once the member has had any debt.
    pub defaulted: bool,
    /// The last round the member paid; 0 if none.
    pub paid_round: u32,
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
    CircleCancelled = 14,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Joined {
    #[topic]
    pub member: Address,
    pub collateral: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Started {
    pub started_at: u64,
    pub round_secs: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Contributed {
    #[topic]
    pub member: Address,
    #[topic]
    pub round: u32,
    pub on_time: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Missed {
    #[topic]
    pub member: Address,
    #[topic]
    pub round: u32,
    /// Taken from the member's collateral into the pot.
    pub from_collateral: i128,
    /// Added to the member's debt because collateral did not cover it.
    pub debt: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Payout {
    #[topic]
    pub recipient: Address,
    #[topic]
    pub round: u32,
    pub amount: i128,
    pub withheld: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Finished {
    /// Withheld from defaulted members and handed out as compensation.
    pub recovered: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cancelled {
    /// Number of joined members whose collateral became claimable.
    pub refunded_members: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Withdrawn {
    #[topic]
    pub member: Address,
    pub amount: i128,
}

#[contract]
pub struct SavingsCircle;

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

fn set<V: soroban_sdk::IntoVal<Env, soroban_sdk::Val>>(env: &Env, key: &DataKey, value: &V) {
    env.storage().instance().set(key, value);
}

fn config(env: &Env) -> CircleConfig {
    get(env, &DataKey::Config)
}

fn status(env: &Env) -> Status {
    get(env, &DataKey::Status)
}

fn members(env: &Env) -> Map<Address, MemberState> {
    get(env, &DataKey::Members)
}

fn started_at(env: &Env) -> u64 {
    get(env, &DataKey::StartedAt)
}

fn due_at(config: &CircleConfig, started_at: u64, round: u32) -> u64 {
    // round <= 20 and round_secs <= 90 days, so this cannot overflow.
    started_at + u64::from(round) * config.round_secs
}

fn closes_at(config: &CircleConfig, started_at: u64, round: u32) -> u64 {
    due_at(config, started_at, round) + config.grace_secs
}

/// Fails unless the circle is running.
fn cancel_deadline_of(env: &Env, config: &CircleConfig) -> u64 {
    let created_at: u64 = get(env, &DataKey::CreatedAt);
    created_at.saturating_add(config.round_secs.saturating_mul(2))
}

fn require_active(env: &Env) {
    match status(env) {
        Status::Forming => panic_with_error!(env, CircleError::NotStarted),
        Status::Finished => panic_with_error!(env, CircleError::CircleFinished),
        Status::Cancelled => panic_with_error!(env, CircleError::CircleCancelled),
        Status::Active => {}
    }
}

fn record(env: &Env) -> RecordClient<'_> {
    RecordClient::new(env, &get::<Address>(env, &DataKey::Record))
}

/// Hands out `Recovered` to members with a shortfall: first those who never
/// defaulted, then the others, each in payout order. Sets every member's
/// `claimable` and logs each member's finish to the record.
fn finish(env: &Env, config: &CircleConfig, state: &mut Map<Address, MemberState>) {
    let mut left: i128 = get(env, &DataKey::Recovered);
    let recovered = left;
    for defaulted_pass in [false, true] {
        for member in config.members.iter() {
            let mut m = state.get_unchecked(member.clone());
            if m.defaulted != defaulted_pass || left == 0 || m.shortfall == 0 {
                continue;
            }
            let give = m.shortfall.min(left);
            left -= give;
            m.shortfall -= give;
            m.claimable += give;
            state.set(member, m);
        }
    }
    let record = record(env);
    let circle = env.current_contract_address();
    for member in config.members.iter() {
        let mut m = state.get_unchecked(member.clone());
        m.claimable += m.collateral;
        m.collateral = 0;
        record.log_finish(&circle, &member, &m.defaulted);
        state.set(member, m);
    }
    set(env, &DataKey::Recovered, &0i128);
    set(env, &DataKey::Status, &Status::Finished);
    Finished { recovered }.publish(env);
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
        set(&env, &DataKey::Config, &config);
        set(&env, &DataKey::Record, &record);
        set(&env, &DataKey::Status, &Status::Forming);
        set(&env, &DataKey::CreatedAt, &env.ledger().timestamp());
        set(&env, &DataKey::Round, &0u32);
        set(&env, &DataKey::Pot, &0i128);
        set(&env, &DataKey::Recovered, &0i128);
        set(&env, &DataKey::JoinedCount, &0u32);
        set(
            &env,
            &DataKey::Members,
            &Map::<Address, MemberState>::new(&env),
        );
        bump_instance(&env);
    }

    /// Joins the circle, paying one contribution as collateral.
    pub fn join(env: Env, member: Address) {
        member.require_auth();
        let config = config(&env);
        match status(&env) {
            Status::Forming => {}
            Status::Cancelled => panic_with_error!(&env, CircleError::CircleCancelled),
            Status::Active | Status::Finished => {
                panic_with_error!(&env, CircleError::AlreadyStarted)
            }
        }
        if !config.members.contains(&member) {
            panic_with_error!(&env, CircleError::NotInvited);
        }
        let mut state = members(&env);
        if state.contains_key(member.clone()) {
            panic_with_error!(&env, CircleError::AlreadyJoined);
        }
        token::TokenClient::new(&env, &config.asset).transfer(
            &member,
            env.current_contract_address(),
            &config.contribution,
        );
        state.set(
            member.clone(),
            MemberState {
                collateral: config.contribution,
                ..MemberState::default()
            },
        );
        set(&env, &DataKey::Members, &state);
        let joined: u32 = get(&env, &DataKey::JoinedCount);
        set(&env, &DataKey::JoinedCount, &(joined + 1));
        bump_instance(&env);
        Joined {
            member,
            collateral: config.contribution,
        }
        .publish(&env);
    }

    /// Starts round 1. Only the organizer, once every member has joined.
    pub fn start(env: Env) {
        let config = config(&env);
        config.organizer.require_auth();
        match status(&env) {
            Status::Forming => {}
            Status::Cancelled => panic_with_error!(&env, CircleError::CircleCancelled),
            Status::Active | Status::Finished => {
                panic_with_error!(&env, CircleError::AlreadyStarted)
            }
        }
        let joined: u32 = get(&env, &DataKey::JoinedCount);
        if joined < config.members.len() {
            panic_with_error!(&env, CircleError::NotAllJoined);
        }
        let started_at = env.ledger().timestamp();
        set(&env, &DataKey::StartedAt, &started_at);
        set(&env, &DataKey::Round, &1u32);
        set(&env, &DataKey::Status, &Status::Active);
        bump_instance(&env);
        Started {
            started_at,
            round_secs: config.round_secs,
        }
        .publish(&env);
    }

    /// Cancels a forming circle and makes each joined member's collateral
    /// claimable via `withdraw`. The organizer may cancel at any time while
    /// forming; anyone may cancel once `cancel_deadline()` has been reached.
    /// Writes nothing to the savings record.
    pub fn cancel(env: Env) {
        match status(&env) {
            Status::Forming => {}
            Status::Cancelled => panic_with_error!(&env, CircleError::CircleCancelled),
            Status::Active | Status::Finished => {
                panic_with_error!(&env, CircleError::AlreadyStarted)
            }
        }
        let config = config(&env);
        if env.ledger().timestamp() < cancel_deadline_of(&env, &config) {
            config.organizer.require_auth();
        }
        let mut state = members(&env);
        let mut refunded_members = 0u32;
        for member in config.members.iter() {
            if let Some(mut m) = state.get(member.clone()) {
                m.claimable += m.collateral;
                m.collateral = 0;
                state.set(member, m);
                refunded_members += 1;
            }
        }
        set(&env, &DataKey::Members, &state);
        set(&env, &DataKey::Status, &Status::Cancelled);
        bump_instance(&env);
        Cancelled { refunded_members }.publish(&env);
    }

    /// Pays `member`'s contribution for the open round: on time up to its due
    /// time, late until it closes. Logged to the record.
    pub fn contribute(env: Env, member: Address) {
        member.require_auth();
        require_active(&env);
        let config = config(&env);
        let mut state = members(&env);
        let mut m = match state.get(member.clone()) {
            Some(m) => m,
            None => panic_with_error!(&env, CircleError::NotMember),
        };
        let round: u32 = get(&env, &DataKey::Round);
        let started_at = started_at(&env);
        let now = env.ledger().timestamp();
        if now > closes_at(&config, started_at, round) {
            panic_with_error!(&env, CircleError::RoundClosed);
        }
        if m.paid_round == round {
            panic_with_error!(&env, CircleError::AlreadyPaidThisRound);
        }
        let on_time = now <= due_at(&config, started_at, round);
        let outcome = if on_time {
            Outcome::OnTime
        } else {
            Outcome::Late
        };

        token::TokenClient::new(&env, &config.asset).transfer(
            &member,
            env.current_contract_address(),
            &config.contribution,
        );
        m.paid_round = round;
        state.set(member.clone(), m);
        set(&env, &DataKey::Members, &state);
        let pot: i128 = get(&env, &DataKey::Pot);
        set(&env, &DataKey::Pot, &(pot + config.contribution));
        let key = DataKey::Paid(member.clone(), round);
        env.storage().persistent().set(&key, &outcome);
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_THRESHOLD, PERSISTENT_EXTEND_TO);
        bump_instance(&env);

        record(&env).log(
            &env.current_contract_address(),
            &member,
            &round,
            &outcome,
            &config.contribution,
        );
        Contributed {
            member,
            round,
            on_time,
        }
        .publish(&env);
    }

    /// Closes the open round once its late period is over: covers missed
    /// contributions from collateral, pays the pot, and moves to the next
    /// round or finishes the circle. Anyone may call it.
    pub fn close_round(env: Env) {
        require_active(&env);
        let config = config(&env);
        let round: u32 = get(&env, &DataKey::Round);
        let started_at = started_at(&env);
        if env.ledger().timestamp() <= closes_at(&config, started_at, round) {
            panic_with_error!(&env, CircleError::RoundNotOver);
        }
        let circle = env.current_contract_address();
        let record = record(&env);
        let mut state = members(&env);
        let mut pot: i128 = get(&env, &DataKey::Pot);

        // 1. Members who did not pay: take what collateral covers, owe the rest.
        for member in config.members.iter() {
            let mut m = state.get_unchecked(member.clone());
            if m.paid_round == round {
                continue;
            }
            let from_collateral = m.collateral.min(config.contribution);
            let debt = config.contribution - from_collateral;
            m.collateral -= from_collateral;
            pot += from_collateral;
            if debt > 0 {
                m.debt += debt;
                m.defaulted = true;
            }
            state.set(member.clone(), m);
            record.log(&circle, &member, &round, &Outcome::Missed, &0);
            Missed {
                member,
                round,
                from_collateral,
                debt,
            }
            .publish(&env);
        }

        // 2. Pay the recipient, first settling any debt they owe.
        let recipient = config.members.get_unchecked(round - 1);
        let mut r = state.get_unchecked(recipient.clone());
        let withheld = r.debt.min(pot);
        r.debt -= withheld;
        let amount = pot - withheld;
        let full_pot = config.contribution * i128::from(config.members.len());
        r.shortfall += full_pot - pot;
        state.set(recipient.clone(), r);
        let recovered: i128 = get(&env, &DataKey::Recovered);
        set(&env, &DataKey::Recovered, &(recovered + withheld));
        if amount > 0 {
            token::TokenClient::new(&env, &config.asset).transfer(&circle, &recipient, &amount);
        }
        set(&env, &DataKey::Pot, &0i128);
        Payout {
            recipient,
            round,
            amount,
            withheld,
        }
        .publish(&env);

        // 3. Next round, or finish after the last one.
        if round == config.members.len() {
            finish(&env, &config, &mut state);
        } else {
            set(&env, &DataKey::Round, &(round + 1));
        }
        set(&env, &DataKey::Members, &state);
        bump_instance(&env);
    }

    /// Pays `member` what they can claim once the circle has finished or been
    /// cancelled: their remaining collateral plus any compensation.
    pub fn withdraw(env: Env, member: Address) {
        member.require_auth();
        if !matches!(status(&env), Status::Finished | Status::Cancelled) {
            panic_with_error!(&env, CircleError::CircleNotFinished);
        }
        let config = config(&env);
        let mut state = members(&env);
        let mut m = state.get(member.clone()).unwrap_or_default();
        let amount = m.claimable;
        if amount <= 0 {
            panic_with_error!(&env, CircleError::NothingToWithdraw);
        }
        m.claimable = 0;
        state.set(member.clone(), m);
        set(&env, &DataKey::Members, &state);
        bump_instance(&env);
        token::TokenClient::new(&env, &config.asset).transfer(
            &env.current_contract_address(),
            &member,
            &amount,
        );
        Withdrawn { member, amount }.publish(&env);
    }

    pub fn config(env: Env) -> CircleConfig {
        config(&env)
    }

    pub fn record(env: Env) -> Address {
        get(&env, &DataKey::Record)
    }

    pub fn status(env: Env) -> Status {
        status(&env)
    }

    /// The open round, numbered from 1; 0 before the circle starts.
    pub fn round(env: Env) -> u32 {
        get(&env, &DataKey::Round)
    }

    /// Members in payout order.
    pub fn members(env: Env) -> Vec<Address> {
        config(&env).members
    }

    /// Ledger timestamp when the circle was constructed.
    pub fn created_at(env: Env) -> u64 {
        get(&env, &DataKey::CreatedAt)
    }

    /// Timestamp after which anyone may cancel the circle if it is still forming.
    pub fn cancel_deadline(env: Env) -> u64 {
        cancel_deadline_of(&env, &config(&env))
    }

    pub fn started_at(env: Env) -> Option<u64> {
        env.storage().instance().get(&DataKey::StartedAt)
    }

    /// Collected so far for the open round.
    pub fn pot(env: Env) -> i128 {
        get(&env, &DataKey::Pot)
    }

    /// Withheld from defaulted members, not yet handed out.
    pub fn recovered(env: Env) -> i128 {
        get(&env, &DataKey::Recovered)
    }

    /// `member`'s money in the circle, once they have joined.
    pub fn member(env: Env, member: Address) -> Option<MemberState> {
        members(&env).get(member)
    }

    /// How `member`'s contribution for `round` ended: paid on time or late,
    /// missed once the round is closed, or `None` while it is still open.
    pub fn paid(env: Env, member: Address, round: u32) -> Option<Outcome> {
        if let Some(outcome) = env
            .storage()
            .persistent()
            .get(&DataKey::Paid(member.clone(), round))
        {
            return Some(outcome);
        }
        let current: u32 = get(&env, &DataKey::Round);
        let closed = round >= 1
            && (round < current || (round == current && status(&env) == Status::Finished));
        if closed && members(&env).contains_key(member) {
            Some(Outcome::Missed)
        } else {
            None
        }
    }

    /// Who receives the pot of `round`.
    pub fn recipient(env: Env, round: u32) -> Option<Address> {
        if round == 0 {
            return None;
        }
        config(&env).members.get(round - 1)
    }

    /// When `round` is due, once the circle has started.
    pub fn due_at(env: Env, round: u32) -> Option<u64> {
        let config = config(&env);
        let started_at: u64 = env.storage().instance().get(&DataKey::StartedAt)?;
        (round >= 1 && round <= config.members.len()).then(|| due_at(&config, started_at, round))
    }

    /// When `round` stops taking contributions, once the circle has started.
    pub fn closes_at(env: Env, round: u32) -> Option<u64> {
        let config = config(&env);
        let started_at: u64 = env.storage().instance().get(&DataKey::StartedAt)?;
        (round >= 1 && round <= config.members.len()).then(|| closes_at(&config, started_at, round))
    }
}

#[cfg(test)]
mod test;
