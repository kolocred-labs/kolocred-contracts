extern crate std;

use super::*;
use kolocred_record::{SavingsRecord, SavingsRecordClient, Summary};
use kolocred_types::DAY_SECS;
use soroban_sdk::{
    testutils::{Address as _, Ledger as _, MockAuth, MockAuthInvoke},
    token::{StellarAssetClient, TokenClient},
    xdr::ScErrorType,
    Env, Error, IntoVal, Vec,
};

const C: i128 = 100;
const START: u64 = 1_000;
const ROUND: u64 = 100;
const GRACE: u64 = 20;
const FUNDS: i128 = 10 * C;

struct Setup {
    env: Env,
    circle: SavingsCircleClient<'static>,
    record: SavingsRecordClient<'static>,
    token: TokenClient<'static>,
    organizer: Address,
    members: std::vec::Vec<Address>,
}

impl Setup {
    /// A forming circle of `n` members, each funded with `FUNDS`, registered
    /// with a real record contract. Every auth is mocked.
    fn new(n: u32) -> Self {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().set_timestamp(START);

        let issuer = Address::generate(&env);
        let sac = env.register_stellar_asset_contract_v2(issuer);
        let token = TokenClient::new(&env, &sac.address());
        let minter = StellarAssetClient::new(&env, &sac.address());

        let mut list = Vec::new(&env);
        let mut members = std::vec::Vec::new();
        for _ in 0..n {
            let member = Address::generate(&env);
            minter.mint(&member, &FUNDS);
            list.push_back(member.clone());
            members.push(member);
        }
        let organizer = members[0].clone();

        let record_id = env.register(SavingsRecord, (Address::generate(&env),));
        let record = SavingsRecordClient::new(&env, &record_id);
        record.set_factory(&Address::generate(&env));

        let config = CircleConfig {
            organizer: organizer.clone(),
            asset: sac.address(),
            contribution: C,
            collateral_rounds: 1,
            members: list,
            round_secs: ROUND,
            grace_secs: GRACE,
        };
        let circle_id = env.register(SavingsCircle, (config, record_id.clone()));
        record.register_circle(&circle_id);
        let circle = SavingsCircleClient::new(&env, &circle_id);

        Setup {
            env,
            circle,
            record,
            token,
            organizer,
            members,
        }
    }

    /// Every member joins and the organizer starts at `START`.
    fn started(n: u32) -> Self {
        let s = Self::new(n);
        for member in &s.members {
            s.circle.join(member);
        }
        s.circle.start();
        s
    }

    fn at(&self, timestamp: u64) {
        self.env.ledger().set_timestamp(timestamp);
    }

    /// A time well before round `r` is due.
    fn on_time(&self, r: u32) {
        self.at(START + u64::from(r) * ROUND - ROUND / 2);
    }

    /// A time after round `r` is due, inside its late period.
    fn late(&self, r: u32) {
        self.at(START + u64::from(r) * ROUND + GRACE / 2);
    }

    /// The first time round `r` can be closed.
    fn after_close(&self, r: u32) {
        self.at(START + u64::from(r) * ROUND + GRACE + 1);
    }

    /// Plays round `r`: everyone not in `skip` pays on time, then it closes.
    fn round(&self, r: u32, skip: &[usize]) {
        self.on_time(r);
        for (i, member) in self.members.iter().enumerate() {
            if !skip.contains(&i) {
                self.circle.contribute(member);
            }
        }
        self.after_close(r);
        self.circle.close_round();
    }

    fn balance(&self, i: usize) -> i128 {
        self.token.balance(&self.members[i])
    }

    /// Withdraws for every member with something to claim, then checks that
    /// the circle holds nothing and no member's money was created or lost.
    fn withdraw_all_and_check_conservation(&self) {
        for member in &self.members {
            if self.circle.member(member).unwrap().claimable > 0 {
                self.circle.withdraw(member);
            }
        }
        assert_eq!(self.token.balance(&self.circle.address), 0);
        let total: i128 = (0..self.members.len()).map(|i| self.balance(i)).sum();
        assert_eq!(total, FUNDS * self.members.len() as i128);
    }
}

fn config(env: &Env, members: u32) -> CircleConfig {
    let mut list = Vec::new(env);
    for _ in 0..members {
        list.push_back(Address::generate(env));
    }
    CircleConfig {
        organizer: Address::generate(env),
        asset: Address::generate(env),
        contribution: 50_000_000,
        collateral_rounds: 1,
        members: list,
        round_secs: 7 * DAY_SECS,
        grace_secs: 2 * DAY_SECS,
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

// ---------------------------------------------------------------- constructor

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
    assert_eq!(circle.members(), rules.members);
    assert_eq!(circle.started_at(), None);
    assert_eq!(circle.due_at(&1), None);
    assert_eq!(circle.recipient(&1), Some(rules.members.get_unchecked(0)));
    assert_eq!(circle.recipient(&0), None);
    assert_eq!(circle.recipient(&6), None);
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

// ----------------------------------------------------------------------- join

#[test]
fn join_takes_one_contribution_as_collateral() {
    let s = Setup::new(3);
    let member = &s.members[1];

    s.circle.join(member);

    assert_eq!(s.env.auths()[0].0, *member);
    assert_eq!(s.balance(1), FUNDS - C);
    assert_eq!(s.token.balance(&s.circle.address), C);
    assert_eq!(s.circle.member(member).unwrap().collateral, C);
    assert_eq!(s.circle.member(&s.members[2]), None);
}

#[test]
fn join_refuses_strangers_twice_joining_and_a_started_circle() {
    let s = Setup::new(3);
    assert_eq!(
        s.circle.try_join(&Address::generate(&s.env)),
        Err(Ok(CircleError::NotInvited.into()))
    );
    s.circle.join(&s.members[0]);
    assert_eq!(
        s.circle.try_join(&s.members[0]),
        Err(Ok(CircleError::AlreadyJoined.into()))
    );
    s.circle.join(&s.members[1]);
    s.circle.join(&s.members[2]);
    s.circle.start();
    assert_eq!(
        s.circle.try_join(&s.members[0]),
        Err(Ok(CircleError::AlreadyStarted.into()))
    );
}

#[test]
fn join_needs_the_member_to_sign() {
    let s = Setup::new(3);
    let member = s.members[1].clone();
    let result = s
        .circle
        .mock_auths(&[MockAuth {
            address: &s.organizer,
            invoke: &MockAuthInvoke {
                contract: &s.circle.address,
                fn_name: "join",
                args: (member.clone(),).into_val(&s.env),
                sub_invokes: &[],
            },
        }])
        .try_join(&member);
    assert_auth_failure(result);
    assert_eq!(s.circle.member(&member), None);
}

// ---------------------------------------------------------------------- start

#[test]
fn start_needs_everyone_joined_and_runs_once() {
    let s = Setup::new(3);
    s.circle.join(&s.members[0]);
    s.circle.join(&s.members[1]);
    assert_eq!(
        s.circle.try_start(),
        Err(Ok(CircleError::NotAllJoined.into()))
    );
    s.circle.join(&s.members[2]);

    s.circle.start();

    assert_eq!(s.env.auths()[0].0, s.organizer);
    assert_eq!(s.circle.status(), Status::Active);
    assert_eq!(s.circle.round(), 1);
    assert_eq!(s.circle.started_at(), Some(START));
    assert_eq!(s.circle.due_at(&1), Some(START + ROUND));
    assert_eq!(s.circle.closes_at(&3), Some(START + 3 * ROUND + GRACE));
    assert_eq!(s.circle.due_at(&4), None);
    assert_eq!(
        s.circle.try_start(),
        Err(Ok(CircleError::AlreadyStarted.into()))
    );
}

#[test]
fn start_needs_the_organizer() {
    let s = Setup::new(3);
    for member in &s.members {
        s.circle.join(member);
    }
    let result = s
        .circle
        .mock_auths(&[MockAuth {
            address: &s.members[1],
            invoke: &MockAuthInvoke {
                contract: &s.circle.address,
                fn_name: "start",
                args: ().into_val(&s.env),
                sub_invokes: &[],
            },
        }])
        .try_start();
    assert_auth_failure(result);
    assert_eq!(s.circle.status(), Status::Forming);
}

// ----------------------------------------------------------------- contribute

#[test]
fn contribute_on_time_and_late_is_logged_to_the_record() {
    let s = Setup::started(3);
    s.on_time(1);
    s.circle.contribute(&s.members[0]);
    s.at(START + ROUND); // exactly at the due time is still on time
    s.circle.contribute(&s.members[1]);
    s.late(1);
    s.circle.contribute(&s.members[2]);

    assert_eq!(s.circle.pot(), 3 * C);
    assert_eq!(s.circle.paid(&s.members[0], &1), Some(Outcome::OnTime));
    assert_eq!(s.circle.paid(&s.members[1], &1), Some(Outcome::OnTime));
    assert_eq!(s.circle.paid(&s.members[2], &1), Some(Outcome::Late));
    assert_eq!(
        s.record.outcome(&s.circle.address, &s.members[2], &1),
        Some(Outcome::Late)
    );
    assert_eq!(s.record.summary(&s.members[2]).late, 1);
    assert_eq!(s.record.summary(&s.members[0]).saved, C);
}

#[test]
fn contribute_refuses_paying_twice_after_close_and_outsiders() {
    let s = Setup::started(3);
    s.on_time(1);
    s.circle.contribute(&s.members[0]);
    assert_eq!(
        s.circle.try_contribute(&s.members[0]),
        Err(Ok(CircleError::AlreadyPaidThisRound.into()))
    );
    assert_eq!(
        s.circle.try_contribute(&Address::generate(&s.env)),
        Err(Ok(CircleError::NotMember.into()))
    );
    s.after_close(1);
    assert_eq!(
        s.circle.try_contribute(&s.members[1]),
        Err(Ok(CircleError::RoundClosed.into()))
    );
}

#[test]
fn contribute_and_close_refuse_a_circle_not_started() {
    let s = Setup::new(3);
    assert_eq!(
        s.circle.try_contribute(&s.members[0]),
        Err(Ok(CircleError::NotStarted.into()))
    );
    assert_eq!(
        s.circle.try_close_round(),
        Err(Ok(CircleError::NotStarted.into()))
    );
}

#[test]
fn contribute_needs_the_member_to_sign() {
    let s = Setup::started(3);
    s.on_time(1);
    let member = s.members[1].clone();
    let result = s
        .circle
        .mock_auths(&[MockAuth {
            address: &s.organizer,
            invoke: &MockAuthInvoke {
                contract: &s.circle.address,
                fn_name: "contribute",
                args: (member.clone(),).into_val(&s.env),
                sub_invokes: &[],
            },
        }])
        .try_contribute(&member);
    assert_auth_failure(result);
    assert_eq!(s.circle.pot(), 0);
}

// ---------------------------------------------------------------- close_round

#[test]
fn close_round_waits_for_the_late_period_to_end() {
    let s = Setup::started(3);
    s.at(START + ROUND + GRACE);
    assert_eq!(
        s.circle.try_close_round(),
        Err(Ok(CircleError::RoundNotOver.into()))
    );
    s.after_close(1);
    s.circle.close_round();
    assert_eq!(s.circle.round(), 2);
}

#[test]
fn a_full_five_member_rotation_pays_everyone_once_and_returns_collateral() {
    let s = Setup::started(5);
    for r in 1..=5 {
        s.round(r, &[]);
    }

    assert_eq!(s.circle.status(), Status::Finished);
    for i in 0..5 {
        // Paid 5 contributions and collateral, received one pot of 5.
        assert_eq!(s.balance(i), FUNDS - C - 5 * C + 5 * C);
        assert_eq!(s.circle.member(&s.members[i]).unwrap().claimable, C);
        assert_eq!(
            s.record.summary(&s.members[i]),
            Summary {
                on_time: 5,
                late: 0,
                missed: 0,
                saved: 5 * C,
                circles_completed: 1,
                circles_defaulted: 0,
            }
        );
    }
    s.withdraw_all_and_check_conservation();
    for i in 0..5 {
        assert_eq!(s.balance(i), FUNDS);
    }
    assert_eq!(
        s.circle.try_close_round(),
        Err(Ok(CircleError::CircleFinished.into()))
    );
    assert_eq!(
        s.circle.try_contribute(&s.members[0]),
        Err(Ok(CircleError::CircleFinished.into()))
    );
}

#[test]
fn a_late_payment_still_fills_the_pot_and_is_recorded_as_late() {
    let s = Setup::started(5);
    s.on_time(1);
    for i in 0..4 {
        s.circle.contribute(&s.members[i]);
    }
    s.late(1);
    s.circle.contribute(&s.members[4]);
    s.after_close(1);
    s.circle.close_round();

    // The first member received a full pot.
    assert_eq!(s.balance(0), FUNDS - C - C + 5 * C);
    assert_eq!(s.circle.member(&s.members[0]).unwrap().shortfall, 0);
    for r in 2..=5 {
        s.round(r, &[]);
    }
    let late = s.record.summary(&s.members[4]);
    assert_eq!((late.on_time, late.late, late.missed), (4, 1, 0));
    assert_eq!(late.circles_completed, 1);
    s.withdraw_all_and_check_conservation();
}

#[test]
fn a_missed_payment_is_paid_from_collateral_so_the_pot_is_full() {
    let s = Setup::started(5);
    s.round(1, &[]);
    s.round(2, &[3]);

    // Round 2's recipient still got a full pot.
    assert_eq!(s.balance(1), FUNDS - C - 2 * C + 5 * C);
    let missed = s.circle.member(&s.members[3]).unwrap();
    assert_eq!(
        (missed.collateral, missed.debt, missed.defaulted),
        (0, 0, false)
    );
    assert_eq!(s.circle.paid(&s.members[3], &2), Some(Outcome::Missed));
    assert_eq!(s.circle.paid(&s.members[3], &3), None);

    for r in 3..=5 {
        s.round(r, &[]);
    }
    let summary = s.record.summary(&s.members[3]);
    assert_eq!((summary.on_time, summary.missed), (4, 1));
    // Collateral covered the miss, so the circle counts as completed.
    assert_eq!(
        (summary.circles_completed, summary.circles_defaulted),
        (1, 0)
    );
    assert_eq!(s.circle.member(&s.members[3]).unwrap().claimable, 0);
    assert_eq!(
        s.circle.try_withdraw(&s.members[3]),
        Err(Ok(CircleError::NothingToWithdraw.into()))
    );
    s.withdraw_all_and_check_conservation();
}

#[test]
fn a_default_is_recovered_from_the_defaulters_payout_and_compensates_the_short_pot() {
    let s = Setup::started(5);
    let e = 4; // receives the last pot
    s.round(1, &[]);
    s.round(2, &[e]); // collateral covers it
    s.round(3, &[e]); // nothing left: debt, round 3's pot is short
    assert_eq!(s.balance(2), FUNDS - C - 3 * C + 4 * C);
    let defaulter = s.circle.member(&s.members[e]).unwrap();
    assert_eq!((defaulter.debt, defaulter.defaulted), (C, true));
    assert_eq!(s.circle.member(&s.members[2]).unwrap().shortfall, C);

    s.round(4, &[]);
    s.round(5, &[]);

    // The defaulter's own pot paid the debt first.
    assert_eq!(s.circle.member(&s.members[e]).unwrap().debt, 0);
    // The member who got a short pot was made whole at the end.
    assert_eq!(s.circle.member(&s.members[2]).unwrap().claimable, 2 * C);
    assert_eq!(s.circle.recovered(), 0);

    let summary = s.record.summary(&s.members[e]);
    assert_eq!(
        (summary.on_time, summary.missed, summary.saved),
        (3, 2, 3 * C)
    );
    assert_eq!(
        (summary.circles_completed, summary.circles_defaulted),
        (0, 1)
    );
    assert_eq!(s.record.summary(&s.members[2]).circles_completed, 1);

    s.withdraw_all_and_check_conservation();
    // Everyone but the defaulter ends where they started.
    for i in 0..4 {
        assert_eq!(s.balance(i), FUNDS);
    }
}

#[test]
fn a_debt_that_is_never_recovered_leaves_the_short_pot_uncompensated() {
    let s = Setup::started(3);
    // The first recipient takes the pot, then stops paying.
    s.round(1, &[]);
    s.round(2, &[0]); // collateral covers it
    s.round(3, &[0]); // debt; round 3's pot is short

    let defaulter = s.circle.member(&s.members[0]).unwrap();
    assert_eq!((defaulter.debt, defaulter.defaulted), (C, true));
    assert_eq!(s.circle.member(&s.members[2]).unwrap().claimable, C);
    assert_eq!(s.record.summary(&s.members[0]).circles_defaulted, 1);
    s.withdraw_all_and_check_conservation();
    // The defaulter gained exactly what the last recipient lost.
    assert_eq!(s.balance(0), FUNDS + C);
    assert_eq!(s.balance(2), FUNDS - C);
}

// ------------------------------------------------------------------- withdraw

#[test]
fn withdraw_waits_for_the_end_and_pays_once() {
    let s = Setup::started(3);
    assert_eq!(
        s.circle.try_withdraw(&s.members[0]),
        Err(Ok(CircleError::CircleNotFinished.into()))
    );
    for r in 1..=3 {
        s.round(r, &[]);
    }
    s.circle.withdraw(&s.members[0]);
    assert_eq!(s.balance(0), FUNDS);
    assert_eq!(
        s.circle.try_withdraw(&s.members[0]),
        Err(Ok(CircleError::NothingToWithdraw.into()))
    );
    assert_eq!(
        s.circle.try_withdraw(&Address::generate(&s.env)),
        Err(Ok(CircleError::NothingToWithdraw.into()))
    );
}

fn started_with_collateral(n: u32, collateral_rounds: u32) -> Setup {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(START);

    let issuer = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(issuer);
    let token = TokenClient::new(&env, &sac.address());
    let minter = StellarAssetClient::new(&env, &sac.address());

    let mut list = Vec::new(&env);
    let mut members = std::vec::Vec::new();
    for _ in 0..n {
        let member = Address::generate(&env);
        minter.mint(&member, &FUNDS);
        list.push_back(member.clone());
        members.push(member);
    }
    let organizer = members[0].clone();

    let record_id = env.register(SavingsRecord, (Address::generate(&env),));
    let record = SavingsRecordClient::new(&env, &record_id);
    record.set_factory(&Address::generate(&env));

    let config = CircleConfig {
        organizer: organizer.clone(),
        asset: sac.address(),
        contribution: C,
        collateral_rounds,
        members: list,
        round_secs: ROUND,
        grace_secs: GRACE,
    };
    let circle_id = env.register(SavingsCircle, (config, record_id));
    record.register_circle(&circle_id);
    let circle = SavingsCircleClient::new(&env, &circle_id);

    for member in &members {
        circle.join(member);
    }
    circle.start();

    Setup {
        env,
        circle,
        record,
        token,
        organizer,
        members,
    }
}

#[test]
fn collateral_rounds_3_covers_three_missed_rounds_and_conserves_money() {
    let s = started_with_collateral(5, 3);
    assert_eq!(s.token.balance(&s.circle.address), 5 * 3 * C);

    // Round 1: everyone pays on time; member 0 receives the full pot (5 * C).
    s.on_time(1);
    for m in &s.members {
        s.circle.contribute(m);
    }
    s.after_close(1);
    s.circle.close_round();

    // Rounds 2, 3, 4: member 0 misses all three; collateral (3 * C) covers each
    // round so recipients 1, 2, and 3 still receive full pots (5 * C).
    for r in 2..=4u32 {
        s.on_time(r);
        for m in &s.members[1..] {
            s.circle.contribute(m);
        }
        let recipient = &s.members[(r - 1) as usize];
        let before = s.token.balance(recipient);
        s.after_close(r);
        s.circle.close_round();
        assert_eq!(s.token.balance(recipient) - before, 5 * C);
    }

    // Round 5: everyone pays on time.
    s.on_time(5);
    for m in &s.members {
        s.circle.contribute(m);
    }
    s.after_close(5);
    s.circle.close_round();

    assert_eq!(s.circle.status(), Status::Finished);
    // Member 0 used all 3 rounds of collateral, incurred no debt, and has nothing left to withdraw.
    let m0 = s.circle.member(&s.members[0]).unwrap();
    assert!(!m0.defaulted);
    assert_eq!(m0.debt, 0);
    assert_eq!(m0.claimable, 0);
    assert_eq!(s.record.summary(&s.members[0]).circles_completed, 1);
    assert_eq!(s.record.summary(&s.members[0]).circles_defaulted, 0);

    // Every other member withdraws their full 3 * C collateral; circle balance ends at zero.
    for m in &s.members[1..] {
        let before = s.token.balance(m);
        s.circle.withdraw(m);
        assert_eq!(s.token.balance(m) - before, 3 * C);
        assert_eq!(s.token.balance(m), FUNDS);
    }
    assert_eq!(s.token.balance(&s.circle.address), 0);
}

#[test]
fn collateral_rounds_returns_unused_collateral_on_withdraw() {
    let s = started_with_collateral(4, 2);

    // Member 1 misses round 1 only; pays rounds 2..=4.
    for r in 1..=4u32 {
        s.on_time(r);
        for (i, m) in s.members.iter().enumerate() {
            if r == 1 && i == 1 {
                continue;
            }
            s.circle.contribute(m);
        }
        s.after_close(r);
        s.circle.close_round();
    }

    // Member 1 posted 2 * C, used 1 * C for round 1, and withdraws the remaining 1 * C.
    let before = s.token.balance(&s.members[1]);
    s.circle.withdraw(&s.members[1]);
    assert_eq!(s.token.balance(&s.members[1]) - before, C);

    for (i, m) in s.members.iter().enumerate() {
        if i != 1 {
            s.circle.withdraw(m);
        }
    }
    assert_eq!(s.token.balance(&s.circle.address), 0);
}

#[test]
#[should_panic(expected = "Error(Contract, #1)")]
fn constructor_refuses_collateral_rounds_equal_to_members() {
    let _ = started_with_collateral(4, 4);
}
