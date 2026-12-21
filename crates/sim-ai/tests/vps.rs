//! The player's VPs on the `us_east_hubs` scenario: hiring and firing, pay,
//! each VP acting only for its own system, the player's own changes
//! winning, and skill changing how much a VP looks at.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use sim_ai::{AiConfig, RivalAi};
use sim_core::command::{Command, CommandError, apply};
use sim_core::game_data::{DataSources, GameData};
use sim_core::report::TurnReport;
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::turn::{AiTurn, advance_month_with_ai};
use sim_core::vp::{MAX_SKILL, VpPlan, VpRole};
use sim_core::world::World;

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const AI_TOML: &str = include_str!("../../../data/ai_profiles.toml");
const US_EAST_TOML: &str = include_str!("../../../data/scenarios/us_east_hubs.toml");

fn data() -> &'static GameData {
    static DATA: OnceLock<GameData> = OnceLock::new();
    DATA.get_or_init(|| GameData::load(&SOURCES).unwrap())
}

fn ai() -> &'static RivalAi {
    static AI: OnceLock<RivalAi> = OnceLock::new();
    AI.get_or_init(|| RivalAi::new(AiConfig::from_toml(AI_TOML, data()).unwrap()))
}

fn start() -> World {
    let scenario = Scenario::from_toml("us_east_hubs.toml", US_EAST_TOML).unwrap();
    scenario.build_world(data(), scenario.seed).unwrap()
}

fn hire(world: &mut World, role: VpRole, skill: u8, plan: VpPlan) -> Result<(), CommandError> {
    apply(
        world,
        data(),
        &Command::HireVp {
            airline: PLAYER,
            role,
            skill,
            plan,
        },
    )
    .map(|_| ())
}

/// Plays `turns` months; `commands` are the player's commands of the last month.
fn run(world: &mut World, turns: u32, commands: &[Command]) -> Vec<TurnReport> {
    let mut reports: Vec<TurnReport> = Vec::new();
    for t in 0..turns {
        let turn = AiTurn {
            ai: ai(),
            last_report: reports.last(),
        };
        let mine = if t + 1 == turns { commands } else { &[] };
        reports.push(advance_month_with_ai(world, data(), mine, turn, &mut |_| {}));
    }
    reports
}

#[test]
fn hiring_rules() {
    let mut world = start();
    assert_eq!(
        hire(&mut world, VpRole::Pricing, 0, VpPlan::Salary).err(),
        Some(CommandError::BadVpSkill { max: MAX_SKILL })
    );
    assert_eq!(
        hire(&mut world, VpRole::Pricing, MAX_SKILL + 1, VpPlan::Salary).err(),
        Some(CommandError::BadVpSkill { max: MAX_SKILL })
    );
    hire(&mut world, VpRole::Pricing, 2, VpPlan::Salary).unwrap();
    hire(&mut world, VpRole::Pricing, 4, VpPlan::RevenueShare).unwrap();
    let vps = &world.airlines[PLAYER.index()].vps;
    assert_eq!(vps.len(), 1, "hiring again changes the VP");
    assert_eq!((vps[0].skill, vps[0].plan), (4, VpPlan::RevenueShare));
    let fire = Command::FireVp {
        airline: PLAYER,
        role: VpRole::Pricing,
    };
    apply(&mut world, data(), &fire).unwrap();
    assert_eq!(
        apply(&mut world, data(), &fire).err(),
        Some(CommandError::NoVp(VpRole::Pricing))
    );
}

#[test]
fn vps_are_paid_and_act_only_for_their_system() {
    let mut world = start();
    hire(&mut world, VpRole::Pricing, 5, VpPlan::Salary).unwrap();
    hire(&mut world, VpRole::Finance, 3, VpPlan::RevenueShare).unwrap();
    let reports = run(&mut world, 4, &[]);
    let last = reports.last().unwrap();
    let ledger = &last.airlines[PLAYER.index()].ledger;
    let rules = &data().rules.vp;
    let aircraft = last.airlines[PLAYER.index()].active_aircraft;
    let expected = rules.salary_cents_per_aircraft[4] * i64::from(aircraft)
        + (rules.salary_cents_per_aircraft[2] as f64 * aircraft as f64 * rules.revenue_share_salary_share).round()
            as i64
        + ledger.revenue() * i64::from(rules.revenue_share_bp[2]) / 10_000;
    assert_eq!(ledger.management_cents, expected);

    let actions: Vec<_> = reports.iter().flat_map(|r| &r.vp_actions).collect();
    assert!(
        actions.iter().any(|a| a.role == VpRole::Pricing),
        "the pricing VP moved fares"
    );
    for a in &actions {
        assert_eq!(a.airline, PLAYER);
        match a.role {
            VpRole::Pricing => assert!(matches!(a.command, Command::SetFareLevels { .. })),
            VpRole::Finance => assert!(matches!(a.command, Command::Borrow { .. } | Command::Repay { .. })),
            other => panic!("no {other:?} VP was hired"),
        }
    }
}

#[test]
fn the_players_changes_win() {
    let mut world = start();
    hire(&mut world, VpRole::Pricing, 5, VpPlan::Salary).unwrap();
    let mut probe = world.clone();
    let reports = run(&mut probe, 3, &[]);
    let touched: Vec<_> = reports[2]
        .vp_actions
        .iter()
        .filter_map(|a| match a.command {
            Command::SetFareLevels { route, .. } => Some(route),
            _ => None,
        })
        .collect();
    let route = *touched.first().expect("the VP changes some fare in month 3");
    let mine = Command::SetFareLevels {
        route,
        fare_levels_bp: [10000; 4],
    };
    let reports = run(&mut world, 3, std::slice::from_ref(&mine));
    assert!(
        reports[2]
            .vp_actions
            .iter()
            .all(|a| !matches!(a.command, Command::SetFareLevels { route: r, .. } if r == route)),
        "the VP leaves the route the player changed"
    );
    assert_eq!(world.route(route).unwrap().fare_levels_bp, [10000; 4]);
}

#[test]
fn a_skilled_vp_reviews_more_routes() {
    let actions = |skill: u8| {
        let mut world = start();
        hire(&mut world, VpRole::Pricing, skill, VpPlan::Salary).unwrap();
        run(&mut world, 6, &[])
            .iter()
            .map(|r| r.vp_actions.len())
            .sum::<usize>()
    };
    let (low, high) = (actions(1), actions(5));
    assert!(high > low, "skill 5 made {high} changes, skill 1 {low}");
}

#[test]
fn without_vps_the_player_airline_is_left_alone() {
    let mut world = start();
    let reports = run(&mut world, 3, &[]);
    assert!(reports.iter().all(|r| r.vp_actions.is_empty()));
    assert!(
        reports
            .iter()
            .all(|r| r.airlines[PLAYER.index()].ledger.management_cents == 0)
    );
}
