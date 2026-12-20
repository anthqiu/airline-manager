//! Checks of the `us_east_hubs` reference scenario on the real base data.
//!
//! The scenario promises a large airline with hubs at New York JFK,
//! Washington Dulles and Boston whose starting routes all exceed 1000 km and
//! end at a world top-100 airport. These tests keep the file honest when the
//! data or the rules change. Its 60-turn run is checked by `sim-cli run
//! --check` in the determinism CI job.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use sim_core::game_data::{DataSources, GameData};
use sim_core::importance::AirportTier;
use sim_core::report::TurnEvent;
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::schedule::plan_airline;
use sim_core::turn::advance_month;

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const SCENARIO_TOML: &str = include_str!("../../../data/scenarios/us_east_hubs.toml");
const HUBS: [&str; 3] = ["JFK", "IAD", "BOS"];
/// Shortest starting route. Unit: km.
const MIN_DISTANCE_KM: u32 = 1000;

fn load() -> (GameData, Scenario) {
    let data = GameData::load(&SOURCES).unwrap();
    let scenario = Scenario::from_toml("us_east_hubs.toml", SCENARIO_TOML).unwrap();
    (data, scenario)
}

#[test]
fn every_route_leaves_a_hub_for_a_distant_world_top_airport() {
    let (data, scenario) = load();
    let world = scenario.build_world(&data, scenario.seed).unwrap();
    let hubs: BTreeSet<_> = HUBS.iter().map(|code| data.airport_id(code).unwrap()).collect();
    let mut origins = BTreeSet::new();
    for route in &world.routes {
        let (origin, destination) = (data.airport(route.origin()), data.airport(route.destination()));
        assert!(hubs.contains(&route.origin()), "{} is not a hub", origin.iata_code);
        assert!(
            route.flown_km() > MIN_DISTANCE_KM,
            "{}-{} is {} km",
            origin.iata_code,
            destination.iata_code,
            route.flown_km()
        );
        assert_eq!(
            data.airport_importance[route.destination().index()].tier,
            AirportTier::WorldTop,
            "{} is not a world top-100 airport",
            destination.iata_code
        );
        origins.insert(route.origin());
    }
    assert_eq!(origins, hubs);
    assert!(world.routes.len() >= 100, "{} routes", world.routes.len());
}

#[test]
fn the_fleet_flies_every_scheduled_trip() {
    let (data, scenario) = load();
    let world = scenario.build_world(&data, scenario.seed).unwrap();
    let plan = plan_airline(&world, &data, PLAYER);
    assert!(plan.unscheduled.is_empty(), "{:?}", plan.unscheduled);
    assert!(world.aircraft.len() >= 150, "{} aircraft", world.aircraft.len());
}

#[test]
fn the_first_month_flies_the_whole_network() {
    let (data, scenario) = load();
    let mut world = scenario.build_world(&data, scenario.seed).unwrap();
    let commands = scenario.commands_for_turn(&world, &data).unwrap();
    let report = advance_month(&mut world, &data, &commands);
    assert!(
        !report
            .events
            .iter()
            .any(|e| matches!(e, TurnEvent::TripsNotScheduled { .. })),
        "{:?}",
        report.events
    );
    let airline = &report.airlines[PLAYER.index()];
    assert!(airline.passengers > 0);
    assert!(!world.airlines[PLAYER.index()].bankrupt);
}
