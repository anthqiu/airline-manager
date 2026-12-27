//! Integration test of per-configuration fare factors: Concorde selling
//! dearer than the subsonic aircraft it shares a route with, on the real
//! base data and the leased start with London Heathrow as home base.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use sim_core::command::{Command, CommandError, apply};
use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::{AircraftTypeId, AirportId, RouteId};
use sim_core::report::{RouteReport, TurnReport};
use sim_core::scenario::{PLAYER, Scenario, StartChoices};
use sim_core::turn::advance_month;
use sim_core::world::{RouteAssignment, World};

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const LEASED_START_TOML: &str = include_str!("fixtures/leased_start_test.toml");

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

/// The leased start at Heathrow with a Concorde leased and delivered.
fn heathrow_with_concorde() -> World {
    let scenario = Scenario::from_toml("leased_start_test.toml", LEASED_START_TOML).unwrap();
    let choices = StartChoices {
        airline_name: None,
        home_base: Some(airport("LHR")),
        ai_airlines: None,
        random_events: Some(sim_core::events::EventFrequency::Off),
    };
    let mut world = scenario.build_world_with(data(), 11, &choices).unwrap();
    let lease = Command::LeaseAircraft {
        airline: PLAYER,
        aircraft_type: type_id("CONC"),
        term_turns: 24,
        age_years: 0,
        cabin: None,
        retrofits: Default::default(),
    };
    advance_month(&mut world, data(), &[lease]);
    for _ in 1..data().rules.fleet.new_delivery_turns {
        advance_month(&mut world, data(), &[]);
    }
    world
}

fn assignments(world: &World, concorde_factor_bp: Option<u16>) -> Vec<RouteAssignment> {
    let config = |code: &str| {
        let t = type_id(code);
        world.aircraft.iter().find(|a| a.aircraft_type == t).unwrap().config()
    };
    vec![
        RouteAssignment::new(config("A19N"), 7),
        RouteAssignment {
            fare_factor_bp: concorde_factor_bp,
            ..RouteAssignment::new(config("CONC"), 7)
        },
    ]
}

fn run(concorde_factor_bp: Option<u16>) -> (RouteId, Vec<TurnReport>) {
    let data = data();
    let mut world = heathrow_with_concorde();
    let open = Command::OpenRoute {
        airline: PLAYER,
        stops: vec![airport("LHR"), airport("JFK")],
        assignments: assignments(&world, concorde_factor_bp),
        fare_levels_bp: None,
        service_preset: None,
    };
    let route = apply(&mut world, data, &open).unwrap().new_route.unwrap();
    let reports = (0..6).map(|_| advance_month(&mut world, data, &[])).collect();
    (route, reports)
}

fn route_report(report: &TurnReport, route: RouteId) -> &RouteReport {
    report.routes.iter().find(|r| r.route == route).unwrap()
}

#[test]
fn concorde_sells_at_its_own_fare_on_a_shared_route() {
    let (route, reports) = run(Some(20000));
    let last = route_report(reports.last().unwrap(), route);
    let factors: Vec<u16> = last.fare_groups.iter().map(|g| g.fare_factor_bp).collect();
    assert_eq!(factors, vec![10000, 20000]);
    let [subsonic, concorde] = [last.fare_groups[0], last.fare_groups[1]];
    assert!(subsonic.boarded > 0 && concorde.boarded > 0);
    let yield_of = |g: sim_core::report::FareGroupReport| g.ticket_revenue_cents as f64 / f64::from(g.boarded);
    assert!(
        yield_of(concorde) > 1.5 * yield_of(subsonic),
        "Concorde earns more per passenger: {} vs {}",
        yield_of(concorde),
        yield_of(subsonic)
    );
    // The merged route report adds the groups up.
    let seats: u32 = last.segments.iter().map(|s| s.seats.iter().sum::<u32>()).sum();
    assert_eq!(seats, subsonic.seats + concorde.seats);
    let revenue: i64 = last.markets.iter().map(|m| m.ticket_revenue_cents()).sum();
    assert_eq!(revenue, subsonic.ticket_revenue_cents + concorde.ticket_revenue_cents);
    assert_eq!(last.markets.len(), 2, "one market per direction, groups merged");

    // One fare for all: a single group, nothing listed.
    let (route, reports) = run(None);
    assert!(route_report(reports.last().unwrap(), route).fare_groups.is_empty());
}

#[test]
fn fare_factors_stay_within_the_rules() {
    let data = data();
    let world = heathrow_with_concorde();
    let result = apply(
        &mut world.clone(),
        data,
        &Command::OpenRoute {
            airline: PLAYER,
            stops: vec![airport("LHR"), airport("JFK")],
            assignments: assignments(&world, Some(40000)),
            fare_levels_bp: None,
            service_preset: None,
        },
    );
    assert!(matches!(
        result,
        Err(CommandError::FareLevelOutOfBand {
            fare_level_bp: 40000,
            ..
        })
    ));
}
