extern crate std;

use super::*;
use kolocred_record::{SavingsRecord, SavingsRecordClient, Summary};
use proptest::prelude::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    token::{StellarAssetClient, TokenClient},
    Env, Vec,
};
use std::format;
use std::string::String;
use std::vec::Vec as StdVec;

const C: i128 = 100;
const START: u64 = 1_000;
const ROUND: u64 = 100;
const GRACE: u64 = 20;
const FUNDS: i128 = 20 * C;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Choice {
    OnTime,
    Late,
    Missed,
}

#[derive(Clone, Debug)]
struct Scenario {
    members: usize,
    rounds: StdVec<StdVec<Choice>>,
}

fn format_scenario(scenario: &Scenario) -> String {
    let mut out = format!("Scenario(members={}):", scenario.members);
    for (r_idx, choices) in scenario.rounds.iter().enumerate() {
        out.push_str(&format!("\n  round {}: {:?}", r_idx + 1, choices));
    }
    out
}

fn choice_strategy() -> impl Strategy<Value = Choice> {
    prop_oneof![
        Just(Choice::OnTime),
        Just(Choice::Late),
        Just(Choice::Missed),
    ]
}

fn scenario_strategy() -> impl Strategy<Value = Scenario> {
    (3usize..=8).prop_flat_map(|members| {
        prop::collection::vec(
            prop::collection::vec(choice_strategy(), members..=members),
            members..=members,
        )
        .prop_map(move |rounds| Scenario { members, rounds })
    })
}

fn prop_config() -> ProptestConfig {
    let mut cfg = ProptestConfig::default();
    if std::env::var("PROPTEST_CASES").is_err() {
        cfg.cases = 32;
    }
    cfg
}

fn run_scenario(scenario: &Scenario) {
    let n = scenario.members;
    let desc = format_scenario(scenario);
    let full_pot = C * (n as i128);

    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(START);

    let issuer = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(issuer);
    let token = TokenClient::new(&env, &sac.address());
    let minter = StellarAssetClient::new(&env, &sac.address());

    let mut list = Vec::new(&env);
    let mut members = StdVec::with_capacity(n);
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
        organizer,
        asset: sac.address(),
        contribution: C,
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

    let mut on_time_count = std::vec![0u32; n];
    let mut late_count = std::vec![0u32; n];
    let mut missed_count = std::vec![0u32; n];
    let mut total_paid_in = std::vec![C; n]; // initial collateral
    let mut total_received = std::vec![0i128; n];
    let mut collateral_remaining = std::vec![C; n];
    let mut debt_tracked = std::vec![0i128; n];
    let mut withheld_in_payout = std::vec![0i128; n];
    let mut shortfall_tracked = std::vec![0i128; n];

    for (r_idx, round_choices) in scenario.rounds.iter().enumerate() {
        let r = (r_idx + 1) as u32;

        // On-time payments
        env.ledger()
            .set_timestamp(START + u64::from(r) * ROUND - ROUND / 2);
        for (i, &choice) in round_choices.iter().enumerate() {
            if choice == Choice::OnTime {
                circle.contribute(&members[i]);
                on_time_count[i] += 1;
                total_paid_in[i] += C;
            }
        }

        // Late payments
        env.ledger()
            .set_timestamp(START + u64::from(r) * ROUND + GRACE / 2);
        for (i, &choice) in round_choices.iter().enumerate() {
            if choice == Choice::Late {
                circle.contribute(&members[i]);
                late_count[i] += 1;
                total_paid_in[i] += C;
            }
        }

        // Track missed payments before closing the round
        let mut collateral_covers_all_misses = true;
        let mut expected_pot: i128 = 0;
        for (i, &choice) in round_choices.iter().enumerate() {
            match choice {
                Choice::OnTime | Choice::Late => {
                    expected_pot += C;
                }
                Choice::Missed => {
                    missed_count[i] += 1;
                    let from_coll = collateral_remaining[i].min(C);
                    let added_debt = C - from_coll;
                    if added_debt > 0 {
                        collateral_covers_all_misses = false;
                    }
                    collateral_remaining[i] -= from_coll;
                    debt_tracked[i] += added_debt;
                    expected_pot += from_coll;
                }
            }
        }

        let recip = r_idx;
        let recip_balance_before = token.balance(&members[recip]);
        let recip_debt_before = debt_tracked[recip];

        // Close round
        env.ledger()
            .set_timestamp(START + u64::from(r) * ROUND + GRACE + 1);
        circle.close_round();

        let recip_balance_after = token.balance(&members[recip]);
        let payout_received = recip_balance_after - recip_balance_before;
        let expected_withheld = recip_debt_before.min(expected_pot);
        let expected_payout = expected_pot - expected_withheld;

        debt_tracked[recip] -= expected_withheld;
        withheld_in_payout[recip] += expected_withheld;
        shortfall_tracked[recip] += full_pot - expected_pot;
        total_received[recip] += payout_received;

        assert_eq!(
            payout_received, expected_payout,
            "round {r} recipient {recip} payout mismatch (expected {expected_payout}, got {payout_received})\n{desc}"
        );
        assert!(
            payout_received <= full_pot,
            "round {r} recipient {recip} received {payout_received} > full pot {full_pot}\n{desc}"
        );

        // Invariant: whenever collateral covers every missed payment in the round,
        // the pot is full (zero new shortfall) and an un-defaulted recipient receives the full pot.
        if collateral_covers_all_misses {
            assert_eq!(
                expected_pot, full_pot,
                "round {r}: collateral covered all misses but pot {expected_pot} != full_pot {full_pot}\n{desc}"
            );
            assert_eq!(
                shortfall_tracked[recip], 0,
                "round {r}: recipient {recip} incurred shortfall despite full collateral coverage\n{desc}"
            );
            if recip_debt_before == 0 {
                assert_eq!(
                    payout_received, full_pot,
                    "round {r}: debt-free recipient {recip} got {payout_received} instead of full pot {full_pot}\n{desc}"
                );
            }
        }

        // Verify per-round record outcomes match the scenario choices
        for (i, &choice) in round_choices.iter().enumerate() {
            let expected_outcome = match choice {
                Choice::OnTime => Outcome::OnTime,
                Choice::Late => Outcome::Late,
                Choice::Missed => Outcome::Missed,
            };
            assert_eq!(
                record.outcome(&circle.address, &members[i], &r),
                Some(expected_outcome),
                "round {r} member {i} record outcome mismatch\n{desc}"
            );
        }
    }

    assert_eq!(
        circle.status(),
        Status::Finished,
        "circle should be Finished after {n} rounds\n{desc}"
    );

    // Every member withdraws whatever is claimable
    for (i, member) in members.iter().enumerate() {
        let state = circle.member(member).expect("member state must exist");
        let max_claimable = collateral_remaining[i] + shortfall_tracked[i];
        assert!(
            state.claimable >= 0 && state.claimable <= max_claimable,
            "member {i} claimable {} exceeds remaining collateral ({}) + shortfall ({})\n{desc}",
            state.claimable,
            collateral_remaining[i],
            shortfall_tracked[i]
        );

        if state.claimable > 0 {
            let before = token.balance(member);
            circle.withdraw(member);
            let withdrawn = token.balance(member) - before;
            assert_eq!(
                withdrawn, state.claimable,
                "member {i} withdrawn {withdrawn} != claimable {}\n{desc}",
                state.claimable
            );
            total_received[i] += withdrawn;
        }

        // Invariant: no member receives more than they are owed
        // (full pot minus withheld debt, plus any unspent collateral).
        let max_owed = full_pot - withheld_in_payout[i] + collateral_remaining[i];
        assert!(
            total_received[i] <= max_owed,
            "member {i} received {} > max owed {max_owed}\n{desc}",
            total_received[i]
        );
    }

    // Invariant: the circle's token balance ends at zero
    let leftover = token.balance(&circle.address);
    assert_eq!(
        leftover, 0,
        "circle ended with non-zero token balance {leftover}\n{desc}"
    );

    // Invariant: global money conservation (nothing created or lost)
    let total_balances: i128 = members.iter().map(|m| token.balance(m)).sum();
    let initial_supply = FUNDS * (n as i128);
    assert_eq!(
        total_balances, initial_supply,
        "total member balances {total_balances} != initial supply {initial_supply}\n{desc}"
    );
    let sum_in: i128 = total_paid_in.iter().sum();
    let sum_out: i128 = total_received.iter().sum();
    assert_eq!(
        sum_out, sum_in,
        "total paid out ({sum_out}) != total paid in ({sum_in})\n{desc}"
    );

    // Invariant: record summaries match the exact choices made
    for (i, member) in members.iter().enumerate() {
        let expected_defaulted = u32::from(missed_count[i] >= 2);
        let expected_summary = Summary {
            on_time: on_time_count[i],
            late: late_count[i],
            missed: missed_count[i],
            saved: i128::from(on_time_count[i] + late_count[i]) * C,
            circles_completed: 1 - expected_defaulted,
            circles_defaulted: expected_defaulted,
        };
        assert_eq!(
            record.summary(member),
            expected_summary,
            "member {i} record summary mismatch\n{desc}"
        );
    }
}

proptest! {
    #![proptest_config(prop_config())]

    #[test]
    fn circle_conserves_money_and_matches_record(scenario in scenario_strategy()) {
        run_scenario(&scenario);
    }
}

#[test]
fn all_members_miss_every_round_still_conserves_money() {
    for members in [3usize, 8usize] {
        let scenario = Scenario {
            members,
            rounds: std::vec![std::vec![Choice::Missed; members]; members],
        };
        run_scenario(&scenario);
    }
}
