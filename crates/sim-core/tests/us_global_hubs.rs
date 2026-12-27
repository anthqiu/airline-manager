//! Checks of the `us_global_hubs` scenario on the real base data.
//!
//! The scenario promises a very large airline with eight hubs, a worldwide
//! network with seasonal routes and a fleet that can fly all of it in both
//! slot seasons. These tests keep the file and its description honest when
//! the data or the rules change.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use sim_core::command::CommandError;
use sim_core::game_data::{DataSources, GameData};
use sim_core::report::TurnEvent;
use sim_core::scenario::{PLAYER, Scenario, ScenarioError};
use sim_core::schedule::plan_airline;
use sim_core::slots::SeasonKind;
use sim_core::turn::advance_month;

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const SCENARIO_TOML: &str = include_str!("../../../data/scenarios/us_global_hubs.toml");
const HUBS: [&str; 8] = ["ORD", "EWR", "IAD", "IAH", "DEN", "SFO", "LAX", "GUM"];

fn load() -> (GameData, Scenario) {
    let data = GameData::load(&SOURCES).unwrap();
    let scenario = Scenario::from_toml("us_global_hubs.toml", SCENARIO_TOML).unwrap();
    (data, scenario)
}

#[test]
fn the_network_matches_the_description() {
    let (data, scenario) = load();
    let world = scenario.build_world(&data, scenario.seed).unwrap();
    let airline = &world.airlines[PLAYER.index()];
    for code in HUBS {
        assert!(airline.is_hub(data.airport_id(code).unwrap()), "{code}");
    }
    // Guam is part of the domestic network.
    let is_domestic = |country: &str| matches!(country, "US" | "GU" | "PR" | "VI");
    let international = world.routes.iter().filter(|r| {
        let ends = [r.origin(), r.destination()].map(|a| data.airport(a).iso_country.as_str());
        !ends.into_iter().all(is_domestic)
    });
    let numbers = [world.routes.len(), international.count(), world.aircraft.len()];
    for number in numbers {
        assert!(
            scenario.description.contains(&format!(" {number} ")),
            "{numbers:?} do not match {:?}",
            scenario.description
        );
    }
    let countries: BTreeSet<_> = world
        .routes
        .iter()
        .map(|r| data.airport(r.destination()).iso_country.as_str())
        .collect();
    assert!(countries.len() >= 60, "{} countries", countries.len());
}

#[test]
fn seasonal_routes_start_at_their_winter_frequency() {
    let (data, scenario) = load();
    let world = scenario.build_world(&data, scenario.seed).unwrap();
    assert_eq!(scenario.routes.len(), world.routes.len());
    let mut seasonal = 0;
    for (entry, route) in scenario.routes.iter().zip(&world.routes) {
        let assignment = &route.assignments[0];
        assert_eq!(assignment.weekly_round_trips, entry.weekly_round_trips);
        assert_eq!(assignment.seasonal.map(|s| s.summer), entry.summer_weekly_round_trips);
        seasonal += usize::from(assignment.seasonal.is_some());
    }
    assert!(seasonal >= 50, "{seasonal} seasonal routes");
}

#[test]
fn the_first_year_flies_the_network_in_both_seasons() {
    let (data, scenario) = load();
    let mut world = scenario.build_world(&data, scenario.seed).unwrap();
    let plan = plan_airline(&world, &data, PLAYER);
    assert!(plan.unscheduled.is_empty(), "{:?}", plan.unscheduled);
    let weekly_trips: u32 = scenario.routes.iter().map(|r| u32::from(r.weekly_round_trips)).sum();
    let mut seasons = Vec::new();
    for _ in 0..12 {
        let report = advance_month(&mut world, &data, &[]);
        let mut left_out = 0;
        for event in &report.events {
            match event {
                TurnEvent::TripsNotScheduled { round_trips, .. } => left_out += round_trips,
                TurnEvent::SeasonalSchedulesApplied { season, .. } => seasons.push(*season),
                _ => {}
            }
        }
        // Heavy checks may take a few more aircraft than there are spares.
        assert!(
            left_out * 100 <= weekly_trips,
            "{}: {left_out} trips left out",
            report.date
        );
    }
    assert_eq!(seasons, [SeasonKind::Summer, SeasonKind::Winter]);
    assert!(!world.airlines[PLAYER.index()].bankrupt);
}

#[test]
fn a_starting_route_that_fits_no_aircraft_in_summer_is_named() {
    let (data, mut scenario) = load();
    let route = scenario
        .routes
        .iter_mut()
        .find(|r| r.aircraft_type == "A21N-XLR")
        .unwrap();
    // Longest trips are planned first, so this route keeps some of them, but not all.
    route.summer_weekly_round_trips = Some(300);
    let error = scenario.build_world(&data, scenario.seed).unwrap_err();
    assert!(
        matches!(
            &error,
            ScenarioError::InvalidRoute {
                error: CommandError::NotEnoughAircraft { .. },
                ..
            }
        ),
        "{error}"
    );
}
