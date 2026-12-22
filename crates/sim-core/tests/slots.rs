//! Slots at coordinated airports on the `us_east_hubs` scenario, whose
//! player hub Newark is coordinated.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use sim_core::command::{Command, CommandError, apply};
use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::{AirportId, RouteId};
use sim_core::report::TurnEvent;
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::slots::{SeasonKind, airline_movements, is_coordinated, season_of, slot_overview};
use sim_core::turn::advance_month;
use sim_core::world::World;

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const SCENARIO_TOML: &str = include_str!("../../../data/scenarios/us_east_hubs.toml");

fn start() -> (GameData, World, AirportId) {
    let data = GameData::load(&SOURCES).unwrap();
    let scenario = Scenario::from_toml("us_east_hubs.toml", SCENARIO_TOML).unwrap();
    let world = scenario.build_world(&data, scenario.seed).unwrap();
    let ewr = data.airport_id("EWR").unwrap();
    (data, world, ewr)
}

fn held(world: &World, airport: AirportId) -> u32 {
    world
        .slots
        .airport(airport)
        .and_then(|s| s.holding(PLAYER))
        .map_or(0, |h| h.weekly_movements)
}

/// A Newark route of the player and the command that adds one weekly round trip to it.
fn one_more_trip(world: &World, ewr: AirportId) -> (RouteId, Command) {
    let route = world
        .open_routes(PLAYER)
        .find(|r| r.stops.len() == 2 && r.origin() == ewr)
        .unwrap();
    let mut assignments = route.assignments.clone();
    assignments[0].weekly_round_trips += 1;
    (
        route.id,
        Command::SetRouteFleet {
            route: route.id,
            assignments,
        },
    )
}

/// Sets the pool at Newark to `free` slots.
fn set_pool(world: &mut World, ewr: AirportId, free: u32) {
    let index = world.slots.airports.iter().position(|a| a.airport == ewr).unwrap();
    let slots = &mut world.slots.airports[index];
    slots.capacity_weekly_movements = slots.held() + free;
}

#[test]
fn the_starting_network_holds_the_slots_it_flies() {
    let (data, world, ewr) = start();
    assert!(world.slots.enabled);
    assert!(is_coordinated(&data, ewr));
    let needed = airline_movements(&world, PLAYER)[&ewr];
    assert!(needed > 0);
    assert_eq!(held(&world, ewr), needed);
    let slots = world.slots.airport(ewr).unwrap();
    assert!(slots.capacity_weekly_movements >= data.rules.slots.capacity_weekly_movements);
}

#[test]
fn more_trips_take_free_slots_or_are_refused() {
    let (data, mut world, ewr) = start();
    let before = held(&world, ewr);
    let (_, command) = one_more_trip(&world, ewr);

    set_pool(&mut world, ewr, 1);
    let error = apply(&mut world.clone(), &data, &command).unwrap_err();
    assert!(
        matches!(error, CommandError::NoSlots { airport, free: 1, .. } if airport == ewr),
        "{error:?}"
    );

    set_pool(&mut world, ewr, 2);
    apply(&mut world, &data, &command).unwrap();
    assert_eq!(held(&world, ewr), before + 2);
}

#[test]
fn requests_are_granted_from_the_pool_at_the_season_start() {
    let (data, mut world, ewr) = start();
    set_pool(&mut world, ewr, 4);
    apply(
        &mut world,
        &data,
        &Command::RequestSlots {
            airline: PLAYER,
            airport: ewr,
            weekly_movements: 6,
        },
    )
    .unwrap();
    let before = held(&world, ewr);
    // The game starts in month 1; the winter season ends after month 3.
    let mut granted = None;
    for _ in 0..3 {
        let report = advance_month(&mut world, &data, &[]);
        for e in &report.events {
            if let TurnEvent::SlotsAllocated {
                airport,
                requested,
                granted: g,
                ..
            } = e
                && *airport == ewr
            {
                assert_eq!(*requested, 6);
                granted = Some(*g);
            }
        }
    }
    assert_eq!(granted, Some(4));
    assert_eq!(held(&world, ewr), before + 4);
    assert_eq!(world.slots.airport(ewr).unwrap().pool(), 0);
}

#[test]
fn unused_slots_are_lost_at_the_season_end() {
    let (data, mut world, ewr) = start();
    let (route, _) = one_more_trip(&world, ewr);
    apply(&mut world, &data, &Command::CloseRoute { route }).unwrap();
    let needed = airline_movements(&world, PLAYER)[&ewr];
    let before = held(&world, ewr);
    assert!(needed < before);
    let mut lost = 0;
    for _ in 0..3 {
        for e in advance_month(&mut world, &data, &[]).events {
            if let TurnEvent::SlotsLost {
                airport,
                weekly_movements,
                ..
            } = e
                && airport == ewr
            {
                lost += weekly_movements;
            }
        }
    }
    // One route closed is far less than 20% of Newark, so only it counts as unused.
    assert_eq!(lost, 0, "a small unused share is kept");

    // Closing most of the Newark network leaves far less than 80% in use.
    let mut world = start().1;
    let ewr_routes: Vec<RouteId> = world
        .open_routes(PLAYER)
        .filter(|r| r.stops.contains(&ewr))
        .map(|r| r.id)
        .collect();
    for route in &ewr_routes[..ewr_routes.len() / 2] {
        apply(&mut world, &data, &Command::CloseRoute { route: *route }).unwrap();
    }
    let needed = airline_movements(&world, PLAYER)[&ewr];
    for _ in 0..3 {
        advance_month(&mut world, &data, &[]);
    }
    assert_eq!(held(&world, ewr), needed);
}

#[test]
fn slots_the_schedule_needs_cannot_be_returned() {
    let (data, mut world, ewr) = start();
    let error = apply(
        &mut world,
        &data,
        &Command::ReturnSlots {
            airline: PLAYER,
            airport: ewr,
            weekly_movements: 2,
        },
    )
    .unwrap_err();
    assert!(matches!(error, CommandError::SlotsInUse { .. }), "{error:?}");

    let small = data.airports.iter().find(|a| !is_coordinated(&data, a.id)).unwrap().id;
    let error = apply(
        &mut world,
        &data,
        &Command::RequestSlots {
            airline: PLAYER,
            airport: small,
            weekly_movements: 2,
        },
    )
    .unwrap_err();
    assert_eq!(error, CommandError::NotCoordinated(small));
}

#[test]
fn the_overview_lists_the_players_airports_first() {
    let (data, world, ewr) = start();
    let overview = slot_overview(&world, &data, PLAYER);
    assert!(overview.is_enabled);
    assert_eq!(overview.season.kind, SeasonKind::Winter);
    assert_eq!(overview.season.last_month.month, 3);
    assert_eq!(
        overview.airports.len(),
        data.airports.iter().filter(|a| is_coordinated(&data, a.id)).count()
    );
    let first_unused = overview
        .airports
        .iter()
        .position(|r| r.held == 0 && r.needed == 0)
        .unwrap();
    assert!(overview.airports[..first_unused].iter().any(|r| r.airport == ewr));
    assert!(overview.airports[first_unused..].iter().all(|r| r.held == 0));
    let summer = season_of(sim_core::calendar::GameDate { year: 1, month: 4 }, &data);
    assert_eq!(summer.kind, SeasonKind::Summer);
    assert_eq!(summer.last_month.month, 9);
}
