//! The player's VPs using the M4 tools: a network VP giving a seasonal
//! route summer and winter frequencies, a pricing VP pricing Concorde on
//! its own, and a fleet VP storing idle aircraft in a trough. Leased start
//! with London Heathrow as home base.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use sim_ai::{AiConfig, RivalAi};
use sim_core::command::{Command, apply};
use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::{AircraftTypeId, AirportId};
use sim_core::report::TurnReport;
use sim_core::scenario::{PLAYER, Scenario, StartChoices};
use sim_core::turn::{AiTurn, advance_month_with_ai};
use sim_core::vp::{VpPlan, VpRole};
use sim_core::world::{AircraftStatus, RouteAssignment, World};

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const AI_TOML: &str = include_str!("../../../data/ai_profiles.toml");
const LEASED_START_TOML: &str = include_str!("../../sim-core/tests/fixtures/leased_start_test.toml");

fn data() -> &'static GameData {
    static DATA: OnceLock<GameData> = OnceLock::new();
    DATA.get_or_init(|| GameData::load(&SOURCES).unwrap())
}

fn airport(code: &str) -> AirportId {
    data().airport_id(code).unwrap()
}

fn type_id(code: &str) -> AircraftTypeId {
    data().aircraft_type_id(code).unwrap()
}

/// The leased start at Heathrow (two A19Ns and an AT76, no routes) and no AI airlines.
fn heathrow() -> World {
    let scenario = Scenario::from_toml("leased_start_test.toml", LEASED_START_TOML).unwrap();
    let choices = StartChoices {
        airline_name: None,
        home_base: Some(airport("LHR")),
        ai_airlines: Some(0),
        random_events: Some(sim_core::events::EventFrequency::Off),
    };
    scenario.build_world_with(data(), 11, &choices).unwrap()
}

fn config_of(world: &World, code: &str) -> sim_core::cabin::AircraftConfig {
    let t = type_id(code);
    world.aircraft.iter().find(|a| a.aircraft_type == t).unwrap().config()
}

fn hire(world: &mut World, role: VpRole) {
    let hire = Command::HireVp {
        airline: PLAYER,
        role,
        skill: 5,
        plan: VpPlan::Salary,
    };
    apply(world, data(), &hire).unwrap();
}

fn open(world: &mut World, stops: &[&str], assignments: Vec<RouteAssignment>) {
    let open = Command::OpenRoute {
        airline: PLAYER,
        stops: stops.iter().map(|s| airport(s)).collect(),
        assignments,
        fare_levels_bp: None,
        service_preset: None,
    };
    apply(world, data(), &open).unwrap();
}

/// Plays `turns` months with the VPs and the given AI settings.
fn run(world: &mut World, ai: &RivalAi, turns: u32) -> Vec<TurnReport> {
    let mut reports: Vec<TurnReport> = Vec::new();
    for _ in 0..turns {
        let turn = AiTurn {
            ai,
            last_report: reports.last(),
        };
        reports.push(advance_month_with_ai(world, data(), &[], turn, &mut |_| {}));
    }
    reports
}

fn ai_with(replace: &[(&str, &str)]) -> RivalAi {
    let mut toml = AI_TOML.to_string();
    for (from, to) in replace {
        assert!(toml.contains(from), "{from}");
        toml = toml.replace(from, to);
    }
    RivalAi::new(AiConfig::from_toml(&toml, data()).unwrap())
}

#[test]
fn a_network_vp_gives_a_resort_route_summer_and_winter_frequencies() {
    let mut world = heathrow();
    let config = config_of(&world, "A19N");
    open(&mut world, &["LHR", "PMI"], vec![RouteAssignment::new(config, 7)]);
    hire(&mut world, VpRole::Network);
    let reports = run(&mut world, &ai_with(&[]), 4);
    let seasonal = reports
        .iter()
        .flat_map(|r| &r.vp_actions)
        .find_map(|a| match &a.command {
            Command::SetRouteFleet { assignments, .. } => assignments[0].seasonal,
            _ => None,
        });
    let trips = seasonal.expect("the network VP set a seasonal schedule");
    assert!(trips.summer > trips.winter, "Palma is busier in summer: {trips:?}");
    let route = world.open_routes(PLAYER).next().unwrap();
    assert!(route.assignments[0].seasonal.is_some());
}

#[test]
fn a_pricing_vp_prices_concorde_on_its_own() {
    let mut world = heathrow();
    let lease = Command::LeaseAircraft {
        airline: PLAYER,
        aircraft_type: type_id("CONC"),
        term_turns: 24,
        age_years: 0,
        cabin: None,
        retrofits: Default::default(),
    };
    apply(&mut world, data(), &lease).unwrap();
    let ai = ai_with(&[]);
    run(&mut world, &ai, data().rules.fleet.new_delivery_turns);
    let (subsonic, concorde) = (config_of(&world, "A19N"), config_of(&world, "CONC"));
    open(
        &mut world,
        &["LHR", "JFK"],
        vec![RouteAssignment::new(subsonic, 7), RouteAssignment::new(concorde, 7)],
    );
    hire(&mut world, VpRole::Pricing);
    let reports = run(&mut world, &ai, 4);
    let set: Vec<u16> = reports
        .iter()
        .flat_map(|r| &r.vp_actions)
        .filter_map(|a| match a.command {
            Command::SetFareFactor {
                config,
                fare_factor_bp: Some(bp),
                ..
            } => {
                assert_eq!(config, concorde, "only Concorde is priced on its own");
                Some(bp)
            }
            _ => None,
        })
        .collect();
    // About four hours saved one way: 1 + 0.15 per hour.
    assert!(
        set.first().is_some_and(|&bp| (15000..=17500).contains(&bp)),
        "first factor {set:?}"
    );
    let route = world.open_routes(PLAYER).next().unwrap();
    let factor = route
        .assignments
        .iter()
        .find(|a| a.config == concorde)
        .unwrap()
        .fare_factor_bp;
    assert_eq!(factor, set.last().copied());
}

#[test]
fn a_fleet_vp_stores_idle_aircraft_in_a_trough_and_keeps_a_spare() {
    let mut world = heathrow();
    // The AT76 flies; both A19Ns sit idle.
    let config = config_of(&world, "AT76");
    open(&mut world, &["LHR", "MAN"], vec![RouteAssignment::new(config, 7)]);
    hire(&mut world, VpRole::Fleet);
    // Any month whose next three months are below the year's average counts.
    let ai = ai_with(&[("store_below_outlook = 0.92", "store_below_outlook = 1.0")]);
    let reports = run(&mut world, &ai, 12);
    let stored: Vec<_> = reports
        .iter()
        .flat_map(|r| &r.vp_actions)
        .filter(|a| matches!(a.command, Command::StoreAircraft { .. }))
        .collect();
    assert_eq!(stored.len(), 1, "one A19N stored, one kept as a spare");
    let a19n = type_id("A19N");
    let parked = world
        .aircraft
        .iter()
        .filter(|a| a.aircraft_type == a19n && matches!(a.status, AircraftStatus::Stored { .. }))
        .count();
    assert_eq!(parked, 1);
}
