//! Integration tests of aircraft storage and seasonal schedules, on the real
//! base data and the leased start with Singapore as home base.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use sim_core::cabin::AircraftConfig;
use sim_core::command::{Command, CommandError, apply};
use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::{AircraftId, AircraftTypeId, AirportId, RouteId};
use sim_core::report::TurnEvent;
use sim_core::scenario::{PLAYER, Scenario, StartChoices};
use sim_core::slots::{SeasonKind, airline_movements};
use sim_core::turn::advance_month;
use sim_core::world::{AircraftStatus, RouteAssignment, SeasonalTrips, World};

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

/// The leased start based in Singapore (two leased A19Ns and one AT76, no routes).
fn singapore() -> World {
    let scenario = Scenario::from_toml("leased_start_test.toml", LEASED_START_TOML).unwrap();
    let choices = StartChoices {
        airline_name: None,
        home_base: Some(airport("SIN")),
        ai_airlines: None,
        random_events: Some(sim_core::events::EventFrequency::Off),
    };
    scenario.build_world_with(data(), 11, &choices).unwrap()
}

fn first_of(world: &World, code: &str) -> AircraftId {
    let t = type_id(code);
    world.aircraft.iter().find(|a| a.aircraft_type == t).unwrap().id
}

fn config_of(world: &World, code: &str) -> AircraftConfig {
    world.aircraft[first_of(world, code).index()].config()
}

fn open_kul(world: &mut World, assignment: RouteAssignment) -> RouteId {
    apply(
        world,
        data(),
        &Command::OpenRoute {
            airline: PLAYER,
            stops: vec![airport("SIN"), airport("KUL")],
            assignments: vec![assignment],
            fare_levels_bp: None,
            service_preset: None,
        },
    )
    .unwrap()
    .new_route
    .unwrap()
}

#[test]
fn stored_aircraft_pay_storage_and_keep_their_check_clocks() {
    let data = data();
    let fleet = &data.rules.fleet;
    let mut world = singapore();
    let id = first_of(&world, "AT76");
    let before = world.aircraft[id.index()].clone();

    let report = advance_month(&mut world, data, &[Command::StoreAircraft { aircraft: id }]);
    let a = &world.aircraft[id.index()];
    assert!(matches!(a.status, AircraftStatus::Stored { return_turn: None, .. }));
    assert_eq!(a.next_c_check_turn, before.next_c_check_turn + 1);
    assert_eq!(a.next_d_check_turn, before.next_d_check_turn + 1);
    let ledger = &report.airlines[PLAYER.index()].ledger;
    assert_eq!(
        ledger.storage_cents,
        fleet.storage_entry_cents + fleet.storage_monthly_cents
    );
    assert!(a.rotation.is_empty());
    // Storing twice is refused; so is reactivating an active aircraft.
    assert_eq!(
        apply(&mut world.clone(), data, &Command::StoreAircraft { aircraft: id }),
        Err(CommandError::NotStorable(id))
    );
    let other = first_of(&world, "A19N");
    assert_eq!(
        apply(
            &mut world.clone(),
            data,
            &Command::ReactivateAircraft { aircraft: other }
        ),
        Err(CommandError::NotStored(other))
    );

    let report = advance_month(&mut world, data, &[Command::ReactivateAircraft { aircraft: id }]);
    let ledger = &report.airlines[PLAYER.index()].ledger;
    assert_eq!(
        ledger.storage_cents,
        fleet.reactivation_cents + fleet.storage_monthly_cents
    );
    assert!(!world.aircraft[id.index()].is_available_at(world.date.turn_index() - 1));
    let report = advance_month(&mut world, data, &[]);
    assert_eq!(world.aircraft[id.index()].status, AircraftStatus::Active);
    assert!(report.events.contains(&TurnEvent::AircraftReactivated { aircraft: id }));
    assert_eq!(report.airlines[PLAYER.index()].ledger.storage_cents, 0);
}

#[test]
fn an_aircraft_the_schedule_needs_cannot_be_stored() {
    let data = data();
    let mut world = singapore();
    let config = config_of(&world, "AT76");
    open_kul(&mut world, RouteAssignment::new(config, 40));
    let id = first_of(&world, "AT76");
    assert!(matches!(
        apply(&mut world, data, &Command::StoreAircraft { aircraft: id }),
        Err(CommandError::NotEnoughAircraft { .. })
    ));
}

#[test]
fn seasonal_schedules_switch_at_the_season_start_and_hold_peak_slots() {
    let data = data();
    let mut world = singapore();
    let config = config_of(&world, "A19N");
    let seasonal = SeasonalTrips { summer: 14, winter: 7 };
    let route = open_kul(
        &mut world,
        RouteAssignment {
            seasonal: Some(seasonal),
            ..RouteAssignment::new(config, 1)
        },
    );
    // The game starts in month 1: winter.
    assert_eq!(world.routes[route.index()].assignments[0].weekly_round_trips, 7);
    // Slots are needed for the busier season.
    assert_eq!(airline_movements(&world, PLAYER)[&airport("SIN")], 28);

    let summer_start = data.rules.slots.season_start_months[0];
    let mut switched = None;
    for _ in 0..12 {
        let report = advance_month(&mut world, data, &[]);
        if let Some(TurnEvent::SeasonalSchedulesApplied { season, routes, .. }) = report
            .events
            .iter()
            .find(|e| matches!(e, TurnEvent::SeasonalSchedulesApplied { .. }))
        {
            switched = Some((report.date.month, *season, *routes));
            break;
        }
    }
    assert_eq!(switched, Some((summer_start, SeasonKind::Summer, 1)));
    assert_eq!(world.routes[route.index()].assignments[0].weekly_round_trips, 14);
}

#[test]
fn a_seasonal_schedule_must_fit_the_fleet_in_both_seasons() {
    let data = data();
    let mut world = singapore();
    let config = config_of(&world, "A19N");
    let route = open_kul(&mut world, RouteAssignment::new(config, 7));
    // Far more summer trips than two A19Ns can fly.
    let result = apply(
        &mut world,
        data,
        &Command::SetRouteFleet {
            route,
            assignments: vec![RouteAssignment {
                seasonal: Some(SeasonalTrips { summer: 200, winter: 7 }),
                ..RouteAssignment::new(config, 7)
            }],
        },
    );
    assert!(matches!(result, Err(CommandError::NotEnoughAircraft { .. })));
    let result = apply(
        &mut world,
        data,
        &Command::SetRouteFleet {
            route,
            assignments: vec![RouteAssignment {
                seasonal: Some(SeasonalTrips { summer: 7, winter: 0 }),
                ..RouteAssignment::new(config, 7)
            }],
        },
    );
    assert_eq!(result, Err(CommandError::ZeroFrequency));
}
