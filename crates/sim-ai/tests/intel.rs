//! Market intelligence on the `us_east_hubs` scenario with AI rivals: the
//! map's airport and route views and the competitor detail show other
//! airlines only while the intelligence VP is employed.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use sim_ai::{AiConfig, RivalAi, found_rivals};
use sim_core::command::{Command, apply};
use sim_core::game_data::{DataSources, GameData};
use sim_core::intel::{TOP_MARKETS, airport_detail, competitor_detail, has_intel, route_info};
use sim_core::query::route_detail;
use sim_core::report::TurnReport;
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::turn::{AiTurn, advance_month_with_ai};
use sim_core::vp::VpPlan;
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

/// The scenario after two months, so every route has results.
fn played() -> &'static (World, Vec<TurnReport>) {
    static PLAYED: OnceLock<(World, Vec<TurnReport>)> = OnceLock::new();
    PLAYED.get_or_init(|| {
        let ai = RivalAi::new(AiConfig::from_toml(AI_TOML, data()).unwrap());
        let scenario = Scenario::from_toml("us_east_hubs.toml", US_EAST_TOML).unwrap();
        let mut world = scenario.build_world(data(), scenario.seed).unwrap();
        found_rivals(&mut world, data(), ai.config(), 8);
        let mut reports: Vec<TurnReport> = Vec::new();
        for _ in 0..2 {
            let turn = AiTurn {
                ai: &ai,
                last_report: reports.last(),
            };
            reports.push(advance_month_with_ai(&mut world, data(), &[], turn, &mut |_| {}));
        }
        (world, reports)
    })
}

fn with_intel(world: &World) -> World {
    let mut world = world.clone();
    apply(
        &mut world,
        data(),
        &Command::HireVp {
            airline: PLAYER,
            role: data().rules.vp.intel_role,
            skill: 1,
            plan: VpPlan::Salary,
        },
    )
    .unwrap();
    world
}

#[test]
fn airport_detail_hides_other_airlines_without_the_vp() {
    let (world, reports) = played();
    let home = world.airline(PLAYER).unwrap().home_base;
    let plain = airport_detail(world, data(), PLAYER, home, reports.last()).unwrap();
    assert!(!has_intel(world, data(), PLAYER));
    assert!(plain.is_home_base && plain.is_hub);
    assert!(plain.airlines.is_none());
    assert!(!plain.own_routes.is_empty());
    assert!(plain.own_weekly_movements > 0);
    assert!(plain.all_weekly_movements >= plain.own_weekly_movements);
    assert!(plain.city_monthly_demand > 0);
    assert!(!plain.top_markets.is_empty() && plain.top_markets.len() <= TOP_MARKETS);
    assert!(
        plain
            .top_markets
            .windows(2)
            .all(|w| w[0].monthly_demand >= w[1].monthly_demand)
    );

    let world = with_intel(world);
    let full = airport_detail(&world, data(), PLAYER, home, reports.last()).unwrap();
    let airlines = full.airlines.unwrap();
    assert_eq!(airlines.len() as u32, full.airline_count);
    assert!(airlines.iter().any(|a| a.is_self));
    assert_eq!(
        airlines.iter().map(|a| a.weekly_movements).sum::<u32>(),
        full.all_weekly_movements
    );
}

#[test]
fn route_info_shows_competition_only_with_the_vp() {
    let (world, reports) = played();
    let last = reports.last();
    // A player route that shares a market with some rival.
    let world_intel = with_intel(world);
    let (own, info) = world
        .open_routes(PLAYER)
        .find_map(|r| {
            let info = route_info(&world_intel, data(), PLAYER, r.id, last).unwrap();
            info.competing
                .as_ref()
                .is_some_and(|c| c.iter().any(|x| !x.is_self))
                .then_some((r.id, info))
        })
        .expect("some player route has a rival");
    assert!(info.is_own && info.row.is_some());
    let rival = info.competing.unwrap().into_iter().find(|c| !c.is_self).unwrap();
    assert!(!rival.shared_markets.is_empty());
    assert!(rival.fares_cents[3].is_some_and(|f| f > 0));
    assert!(
        info.markets
            .iter()
            .all(|m| m.fares_cents.is_some_and(|f| f[3].is_some()))
    );

    let plain = route_info(world, data(), PLAYER, own, last).unwrap();
    assert!(plain.competing.is_none() && !plain.has_intel);
    assert!(plain.row.is_some());
    assert!(
        plain
            .markets
            .iter()
            .all(|m| m.carriers.iter().all(|c| c.airline == PLAYER))
    );
    let detail = route_detail(world, data(), PLAYER, own, reports).unwrap();
    assert!(!detail.has_intel);
    assert!(
        detail
            .markets
            .iter()
            .all(|m| m.carriers.iter().all(|c| c.airline == PLAYER))
    );

    // The rival's own route: nothing but its shape without the VP.
    let theirs = route_info(world, data(), PLAYER, rival.route, last).unwrap();
    assert!(!theirs.is_own && theirs.row.is_none());
    assert!(theirs.markets.iter().all(|m| m.fares_cents.is_none()));
    let theirs = route_info(&world_intel, data(), PLAYER, rival.route, last).unwrap();
    assert!(theirs.row.is_some());
}

#[test]
fn competitor_detail_needs_the_vp_except_for_yourself() {
    let (world, reports) = played();
    let last = reports.last();
    let rival = world
        .airlines
        .iter()
        .find(|a| a.id != PLAYER && !a.dissolved)
        .unwrap()
        .id;
    let own = competitor_detail(world, data(), PLAYER, PLAYER, last).unwrap();
    assert!(own.is_self && own.routes.is_some() && own.fleet.is_some());
    let locked = competitor_detail(world, data(), PLAYER, rival, last).unwrap();
    assert!(locked.routes.is_none() && locked.fleet.is_none());

    let world = with_intel(world);
    let open = competitor_detail(&world, data(), PLAYER, rival, last).unwrap();
    let routes = open.routes.unwrap();
    let fleet = open.fleet.unwrap();
    assert_eq!(routes.len(), world.open_routes(rival).count());
    let aircraft = world
        .aircraft
        .iter()
        .filter(|a| a.airline == rival && a.is_in_fleet())
        .count() as u32;
    assert_eq!(fleet.iter().map(|g| g.in_service + g.on_order).sum::<u32>(), aircraft);
}
