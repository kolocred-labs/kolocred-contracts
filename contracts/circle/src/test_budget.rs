extern crate std;

use super::*;
use kolocred_record::{SavingsRecord, SavingsRecordClient};
use kolocred_types::MAX_MEMBERS;
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    token::StellarAssetClient,
    Env, Vec,
};
use std::println;

const BUDGETS_JSON: &str = include_str!("../../../resource-budgets.json");

const C: i128 = 100;
const START: u64 = 1_000;
const ROUND: u64 = 100;
const GRACE: u64 = 20;
const FUNDS: i128 = 25 * C;

#[derive(Debug, Clone, Copy)]
struct BudgetLimits {
    cpu_insns: u64,
    mem_bytes: u64,
    read_entries: u32,
    write_entries: u32,
}

fn parse_u64_field(section: &str, key: &str) -> u64 {
    let needle = std::format!("\"{key}\"");
    let idx = section
        .find(&needle)
        .unwrap_or_else(|| panic!("missing key {key} in resource-budgets.json"));
    let after_colon = &section[idx + needle.len()..];
    let colon = after_colon
        .find(':')
        .unwrap_or_else(|| panic!("missing ':' after {key}"));
    let rest = after_colon[colon + 1..].trim_start();
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end]
        .parse::<u64>()
        .unwrap_or_else(|e| panic!("invalid integer for {key}: {e}"))
}

fn load_limits(section_name: &str) -> BudgetLimits {
    let needle = std::format!("\"{section_name}\"");
    let start = BUDGETS_JSON
        .find(&needle)
        .unwrap_or_else(|| panic!("missing section {section_name} in resource-budgets.json"));
    let brace_open = BUDGETS_JSON[start..]
        .find('{')
        .unwrap_or_else(|| panic!("missing '{{' for {section_name}"))
        + start;
    let brace_close = BUDGETS_JSON[brace_open..]
        .find('}')
        .unwrap_or_else(|| panic!("missing '}}' for {section_name}"))
        + brace_open;
    let section = &BUDGETS_JSON[brace_open..=brace_close];
    BudgetLimits {
        cpu_insns: parse_u64_field(section, "cpu_insns"),
        mem_bytes: parse_u64_field(section, "mem_bytes"),
        read_entries: parse_u64_field(section, "read_entries") as u32,
        write_entries: parse_u64_field(section, "write_entries") as u32,
    }
}

/// Measures `close_round` on a 20-member (`MAX_MEMBERS`) circle where some
/// members pay on time, some pay late, and some miss, checking both a mid-round
/// close and the final round (which also runs `finish` + `log_finish` for all
/// 20 members) against `resource-budgets.json`.
#[test]
fn close_round_20_members_stays_within_resource_budgets() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(START);

    let issuer = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(issuer);
    let minter = StellarAssetClient::new(&env, &sac.address());

    let mut list = Vec::new(&env);
    let mut members = std::vec::Vec::new();
    for _ in 0..MAX_MEMBERS {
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

    let mid_limits = load_limits("mid_round");
    let final_limits = load_limits("final_round");

    for r in 1..=MAX_MEMBERS {
        env.cost_estimate().budget().reset_unlimited();
        // 10 members pay on time, 5 pay late, 5 miss (so collateral draw, debt,
        // withholding, and shortfall paths are all exercised across the rotation).
        env.ledger()
            .set_timestamp(START + u64::from(r) * ROUND - ROUND / 2);
        for member in &members[0..10] {
            circle.contribute(member);
        }
        env.ledger()
            .set_timestamp(START + u64::from(r) * ROUND + GRACE / 2);
        for member in &members[10..15] {
            circle.contribute(member);
        }

        env.ledger()
            .set_timestamp(START + u64::from(r) * ROUND + GRACE + 1);

        env.cost_estimate().budget().reset_unlimited();
        circle.close_round();
        let cpu = env.cost_estimate().budget().cpu_instruction_cost();
        let mem = env.cost_estimate().budget().memory_bytes_cost();
        let res = env.cost_estimate().resources();
        let reads = res.memory_read_entries + res.disk_read_entries;
        let writes = res.write_entries;

        if r == 2 {
            // Round 2: members 15..20 have exhausted collateral in round 1,
            // so round 2 incurs debt + default + shortfall.
            println!(
                "close_round(20 members, mid round 2): cpu_insns={cpu} (limit {}), mem_bytes={mem} (limit {}), read_entries={reads} (limit {}), write_entries={writes} (limit {})",
                mid_limits.cpu_insns, mid_limits.mem_bytes, mid_limits.read_entries, mid_limits.write_entries
            );
            assert!(
                cpu <= mid_limits.cpu_insns,
                "mid-round close_round cpu_insns {cpu} exceeded budget {}",
                mid_limits.cpu_insns
            );
            assert!(
                mem <= mid_limits.mem_bytes,
                "mid-round close_round mem_bytes {mem} exceeded budget {}",
                mid_limits.mem_bytes
            );
            assert!(
                reads <= mid_limits.read_entries,
                "mid-round close_round read_entries {reads} exceeded budget {}",
                mid_limits.read_entries
            );
            assert!(
                writes <= mid_limits.write_entries,
                "mid-round close_round write_entries {writes} exceeded budget {}",
                mid_limits.write_entries
            );
        } else if r == MAX_MEMBERS {
            // Final round: also executes finish() + log_finish() for all 20 members.
            println!(
                "close_round(20 members, final round 20): cpu_insns={cpu} (limit {}), mem_bytes={mem} (limit {}), read_entries={reads} (limit {}), write_entries={writes} (limit {})",
                final_limits.cpu_insns, final_limits.mem_bytes, final_limits.read_entries, final_limits.write_entries
            );
            assert!(
                cpu <= final_limits.cpu_insns,
                "final-round close_round cpu_insns {cpu} exceeded budget {}",
                final_limits.cpu_insns
            );
            assert!(
                mem <= final_limits.mem_bytes,
                "final-round close_round mem_bytes {mem} exceeded budget {}",
                final_limits.mem_bytes
            );
            assert!(
                reads <= final_limits.read_entries,
                "final-round close_round read_entries {reads} exceeded budget {}",
                final_limits.read_entries
            );
            assert!(
                writes <= final_limits.write_entries,
                "final-round close_round write_entries {writes} exceeded budget {}",
                final_limits.write_entries
            );
        }
    }
    assert_eq!(circle.status(), Status::Finished);
}
