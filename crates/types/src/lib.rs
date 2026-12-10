//! Constants, types and the circle rules shared by the KoloCred contracts.
//!
//! Every item here is part of the specification in `SPEC.md` ("Shared crate
//! `kolocred-types`"); change the specification first.
#![no_std]

use soroban_sdk::{contractclient, contracttype, Address, BytesN, Env, Vec};

/// About one day of ledgers at Stellar's usual 5-second close time.
pub const DAY_IN_LEDGERS: u32 = 17_280;

/// Extend instance storage when fewer than this many ledgers of TTL remain.
pub const INSTANCE_THRESHOLD: u32 = 30 * DAY_IN_LEDGERS;
/// Extend instance storage up to this many ledgers of TTL.
pub const INSTANCE_EXTEND_TO: u32 = 90 * DAY_IN_LEDGERS;

/// Extend a persistent entry when fewer than this many ledgers of TTL remain.
pub const PERSISTENT_THRESHOLD: u32 = 30 * DAY_IN_LEDGERS;
/// Extend a persistent entry up to this many ledgers of TTL.
pub const PERSISTENT_EXTEND_TO: u32 = 90 * DAY_IN_LEDGERS;

/// Ledgers that must pass between proposing and executing an upgrade.
pub const UPGRADE_DELAY_LEDGERS: u32 = 2 * DAY_IN_LEDGERS;

// Each TTL window must extend past its own threshold, or every write would
// trigger another extension. Checked at compile time.
const _: () = assert!(INSTANCE_THRESHOLD < INSTANCE_EXTEND_TO);
const _: () = assert!(PERSISTENT_THRESHOLD < PERSISTENT_EXTEND_TO);

/// Fewest members a circle may have.
pub const MIN_MEMBERS: u32 = 3;
/// Most members a circle may have. Every loop over members is bounded by this.
pub const MAX_MEMBERS: u32 = 20;

/// One day in seconds.
pub const DAY_SECS: u64 = 86_400;
/// Shortest round a circle may have. One minute, so a full rotation can be
/// scripted on testnet; the app offers whole days (docs/DECISIONS.md).
pub const MIN_ROUND_SECS: u64 = 60;
/// Longest round a circle may have.
pub const MAX_ROUND_SECS: u64 = 90 * DAY_SECS;

/// The fixed rules of one circle, chosen by its organizer at creation.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CircleConfig {
    pub organizer: Address,
    /// Stellar Asset Contract of the token members save in (USDC).
    pub asset: Address,
    /// Paid by each member each round.
    pub contribution: i128,
    /// Rounds of contribution each member posts as collateral (`1..members.len()`).
    pub collateral_rounds: u32,
    /// Payout order: `members[r - 1]` receives the pot of round `r`.
    pub members: Vec<Address>,
    pub round_secs: u64,
    /// Late window after each due time; always shorter than a round.
    pub grace_secs: u64,
}

/// How a member's contribution for one round ended.
#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    OnTime,
    Late,
    Missed,
}

/// Why a `CircleConfig` was refused. Each contract maps these to its own
/// typed error.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigIssue {
    TooFewMembers,
    TooManyMembers,
    DuplicateMember,
    InvalidAmount,
    InvalidSchedule,
}

/// Checks a circle's rules. The factory calls this before deploying a circle,
/// and the circle's constructor calls it again, so no circle can exist with
/// rules outside these limits.
pub fn validate_config(config: &CircleConfig) -> Result<(), ConfigIssue> {
    let count = config.members.len();
    if count < MIN_MEMBERS {
        return Err(ConfigIssue::TooFewMembers);
    }
    if count > MAX_MEMBERS {
        return Err(ConfigIssue::TooManyMembers);
    }
    // At most 20 members, so the pairwise check is at most 190 comparisons.
    for i in 0..count {
        let member = config.members.get_unchecked(i);
        for j in (i + 1)..count {
            if config.members.get_unchecked(j) == member {
                return Err(ConfigIssue::DuplicateMember);
            }
        }
    }
    // Collateral must cover at least 1 round and fewer than all rounds, and
    // both the full pot and per-member collateral must fit in an i128.
    if config.contribution <= 0
        || config.collateral_rounds < 1
        || config.collateral_rounds >= count
        || config.contribution.checked_mul(i128::from(count)).is_none()
        || config
            .contribution
            .checked_mul(i128::from(config.collateral_rounds))
            .is_none()
    {
        return Err(ConfigIssue::InvalidAmount);
    }
    if config.round_secs < MIN_ROUND_SECS
        || config.round_secs > MAX_ROUND_SECS
        || config.grace_secs >= config.round_secs
    {
        return Err(ConfigIssue::InvalidSchedule);
    }
    Ok(())
}

/// An upgrade waiting for its time lock to pass.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingUpgrade {
    pub wasm_hash: BytesN<32>,
    pub executable_at_ledger: u32,
}

/// The `record` functions that circles and the factory call. Declared here,
/// not imported from the record crate, so neither contract links the record's
/// code into its own wasm.
#[contractclient(name = "RecordClient")]
pub trait RecordInterface {
    /// Called by the factory in the transaction that deploys `circle`.
    fn register_circle(env: Env, circle: Address);
    /// Called by a circle for each member's contribution or missed round.
    fn log(env: Env, circle: Address, member: Address, round: u32, outcome: Outcome, amount: i128);
    /// Called by a circle for each member when it finishes.
    fn log_finish(env: Env, circle: Address, member: Address, defaulted: bool);
}

#[cfg(test)]
mod test {
    use super::*;
    use soroban_sdk::{testutils::Address as _, Env};

    fn config(env: &Env, members: u32) -> CircleConfig {
        let mut list = Vec::new(env);
        for _ in 0..members {
            list.push_back(Address::generate(env));
        }
        CircleConfig {
            organizer: Address::generate(env),
            asset: Address::generate(env),
            contribution: 10_000_000,
            collateral_rounds: 1,
            members: list,
            round_secs: 7 * DAY_SECS,
            grace_secs: DAY_SECS,
        }
    }

    #[test]
    fn accepts_a_valid_circle_at_both_member_limits() {
        let env = Env::default();
        assert_eq!(validate_config(&config(&env, MIN_MEMBERS)), Ok(()));
        assert_eq!(validate_config(&config(&env, MAX_MEMBERS)), Ok(()));
    }

    #[test]
    fn refuses_too_few_and_too_many_members() {
        let env = Env::default();
        assert_eq!(
            validate_config(&config(&env, MIN_MEMBERS - 1)),
            Err(ConfigIssue::TooFewMembers)
        );
        assert_eq!(
            validate_config(&config(&env, MAX_MEMBERS + 1)),
            Err(ConfigIssue::TooManyMembers)
        );
    }

    #[test]
    fn refuses_a_member_listed_twice() {
        let env = Env::default();
        let mut c = config(&env, 4);
        let first = c.members.get_unchecked(0);
        c.members.set(3, first);
        assert_eq!(validate_config(&c), Err(ConfigIssue::DuplicateMember));
    }

    #[test]
    fn refuses_a_zero_negative_or_overflowing_contribution() {
        let env = Env::default();
        let mut c = config(&env, 5);
        c.contribution = 0;
        assert_eq!(validate_config(&c), Err(ConfigIssue::InvalidAmount));
        c.contribution = -1;
        assert_eq!(validate_config(&c), Err(ConfigIssue::InvalidAmount));
        c.contribution = i128::MAX / 4;
        assert_eq!(validate_config(&c), Err(ConfigIssue::InvalidAmount));
    }

    #[test]
    fn refuses_rounds_outside_the_limits_and_grace_as_long_as_a_round() {
        let env = Env::default();
        let mut c = config(&env, 5);
        c.round_secs = MIN_ROUND_SECS - 1;
        c.grace_secs = 0;
        assert_eq!(validate_config(&c), Err(ConfigIssue::InvalidSchedule));
        c.round_secs = MAX_ROUND_SECS + 1;
        assert_eq!(validate_config(&c), Err(ConfigIssue::InvalidSchedule));
        c.round_secs = 7 * DAY_SECS;
        c.grace_secs = 7 * DAY_SECS;
        assert_eq!(validate_config(&c), Err(ConfigIssue::InvalidSchedule));
        c.grace_secs = 7 * DAY_SECS - 1;
        assert_eq!(validate_config(&c), Ok(()));
    }

    #[test]
    fn validates_collateral_rounds_bounds() {
        let env = Env::default();
        let mut c = config(&env, 5);
        c.collateral_rounds = 0;
        assert_eq!(validate_config(&c), Err(ConfigIssue::InvalidAmount));
        c.collateral_rounds = 5;
        assert_eq!(validate_config(&c), Err(ConfigIssue::InvalidAmount));
        c.collateral_rounds = 4;
        assert_eq!(validate_config(&c), Ok(()));
    }
}
