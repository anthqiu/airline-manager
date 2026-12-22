//! Checks of the `us_east_hubs` reference scenario on the real base data.
//!
//! The scenario promises a large airline with three hubs that each time their
//! departures in waves and own airport property: Newark flies to Europe, San
//! Francisco to Asia-Pacific and Houston to South America, with 737 MAX 9,
//! 787 and 747-8 aircraft and Wi-Fi on every wide body. These tests keep the
//! file honest when the data or the rules change. Its 60-turn run is checked by `sim-cli run
//! --check` in the determinism CI job.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use sim_core::aircraft_type::Body;
use sim_core::command::CommandError;
use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::AirportId;
use sim_core::property::{PropertyKind, monthly_depreciation_cents};
use sim_core::report::TurnEvent;
use sim_core::scenario::{PLAYER, Scenario, ScenarioError};
use sim_core::schedule::plan_airline;
use sim_core::turn::advance_month;
use sim_core::world::RouteClass;

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const SCENARIO_TOML: &str = include_str!("../../../data/scenarios/us_east_hubs.toml");
/// Each hub and the region its long-haul routes fly to.
const HUBS: [(&str, &str); 3] = [
    ("EWR", "europe_central_asia"),
    ("SFO", "east_asia_pacific"),
    ("IAH", "latin_america_caribbean"),
];
const TYPES: [&str; 5] = ["B39M", "B788", "B789", "B78X", "B748"];

fn load() -> (GameData, Scenario) {
    let data = GameData::load(&SOURCES).unwrap();
    let scenario = Scenario::from_toml("us_east_hubs.toml", SCENARIO_TOML).unwrap();
    (data, scenario)
}

fn hub_ids(data: &GameData) -> [AirportId; 3] {
    HUBS.map(|(code, _)| data.airport_id(code).unwrap())
}

#[test]
fn each_hub_flies_long_haul_to_its_own_region() {
    let (data, scenario) = load();
    let world = scenario.build_world(&data, scenario.seed).unwrap();
    let hubs = hub_ids(&data);
    let mut long_haul = [0; 3];
    for route in &world.routes {
        let (origin, destination) = (data.airport(route.origin()), data.airport(route.destination()));
        let hub = hubs.iter().position(|&h| h == route.origin());
        let hub = hub.unwrap_or_else(|| panic!("{} is not a hub", origin.iata_code));
        let city = data.city(data.airport_city[route.destination().index()].unwrap());
        let label = format!("{}-{}", origin.iata_code, destination.iata_code);
        if RouteClass::of(route.flown_km(), &data.rules.service.route_class) == RouteClass::LongHaul {
            assert_eq!(city.region, HUBS[hub].1, "{label}");
            long_haul[hub] += 1;
        } else {
            let near = ["north_america", "latin_america_caribbean"];
            assert!(near.contains(&city.region.as_str()), "{label}");
        }
    }
    assert!(long_haul.iter().all(|&n| n >= 8), "{long_haul:?}");
    assert!(world.routes.len() >= 100, "{} routes", world.routes.len());
}

#[test]
fn every_hub_has_waves_and_open_property() {
    let (data, scenario) = load();
    let world = scenario.build_world(&data, scenario.seed).unwrap();
    let airline = &world.airlines[PLAYER.index()];
    for hub in hub_ids(&data) {
        assert!(airline.is_hub(hub));
        assert!(airline.waves_at(hub) > 0);
        for kind in PropertyKind::ALL {
            let property = airline
                .properties
                .iter()
                .find(|p| p.airport == hub && p.kind == kind)
                .unwrap();
            assert!(property.is_open(world.date.turn_index()));
            let written_off = property.cost_cents - property.book_value_cents;
            assert_eq!(written_off, 36 * monthly_depreciation_cents(property, &data.rules));
        }
    }
    assert_eq!(airline.properties.len(), 9);
    assert_eq!(airline.cash_cents, scenario.airline.cash_cents, "nothing is paid");
}

#[test]
fn wide_bodies_have_wifi_and_only_the_chosen_types_fly() {
    let (data, scenario) = load();
    let world = scenario.build_world(&data, scenario.seed).unwrap();
    for aircraft in &world.aircraft {
        let t = data.aircraft_type(aircraft.aircraft_type);
        assert!(TYPES.contains(&t.type_code.as_str()), "{}", t.type_code);
        assert_eq!(aircraft.retrofits.wifi, t.body == Body::Wide, "{}", t.type_code);
    }
    for code in TYPES {
        let id = data.aircraft_type_id(code).unwrap();
        let flies = |r: &sim_core::world::Route| r.assignments.iter().any(|a| a.config.aircraft_type == id);
        assert!(world.routes.iter().any(flies), "{code} flies no route");
    }
}

#[test]
fn bad_starting_hubs_and_property_are_rejected() {
    let (data, scenario) = load();
    let error = |change: &dyn Fn(&mut Scenario)| {
        let mut scenario = scenario.clone();
        change(&mut scenario);
        scenario.build_world(&data, 1).unwrap_err()
    };
    let setup_error = |e: ScenarioError| match e {
        ScenarioError::InvalidAirportSetup { error, .. } => error,
        other => panic!("{other}"),
    };
    let max = data.rules.hubs.max_waves;
    assert_eq!(
        setup_error(error(&|s| s.hubs[0].waves = max + 1)),
        CommandError::TooManyWaves { max }
    );
    let ewr = data.airport_id("EWR").unwrap();
    assert_eq!(
        setup_error(error(&|s| s.properties.push(s.properties[0].clone()))),
        CommandError::PropertyExists(ewr)
    );
    let jfk = data.airport_id("JFK").unwrap();
    assert_eq!(
        setup_error(error(&|s| s.properties[0].airport = "JFK".into())),
        CommandError::AirportNotServed(jfk)
    );
    let custom = error(&|s| {
        s.custom_start = true;
        s.routes.clear();
    });
    assert!(matches!(custom, ScenarioError::CustomStartWithAirportSetup));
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
