//! Hubs and connecting itineraries on the `us_east_hubs` scenario, whose
//! player airline has its home base at Newark.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use sim_core::command::{Command, CommandError, apply};
use sim_core::connections::hub_overview;
use sim_core::game_data::{DataSources, GameData};
use sim_core::hub_schedule::HubSchedule;
use sim_core::report::TurnReport;
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::schedule::{plan_airline, utc_offset_minutes};
use sim_core::turn::advance_month;
use sim_core::world::{RouteClass, World};

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const SCENARIO_TOML: &str = include_str!("../../../data/scenarios/us_east_hubs.toml");

/// The scenario as it starts: three hubs with their schedules and a fleet sized for them.
fn start_with_schedules() -> (GameData, World) {
    let data = GameData::load(&SOURCES).unwrap();
    let scenario = Scenario::from_toml("us_east_hubs.toml", SCENARIO_TOML).unwrap();
    let world = scenario.build_world(&data, scenario.seed).unwrap();
    (data, world)
}

/// The scenario's network with the home base as its only hub and no schedule,
/// so each test names what it needs.
fn start() -> (GameData, World) {
    let (data, mut world) = start_with_schedules();
    let airline = &mut world.airlines[PLAYER.index()];
    airline.hubs.clear();
    airline.hub_schedules.clear();
    (data, world)
}

fn set_hub(code: &str, is_hub: bool, world: &mut World, data: &GameData) -> Result<(), CommandError> {
    let airport = data.airport_id(code).unwrap();
    apply(
        world,
        data,
        &Command::SetHub {
            airline: PLAYER,
            airport,
            is_hub,
        },
    )
    .map(|_| ())
}

fn connecting(report: &TurnReport) -> u32 {
    report.airlines[PLAYER.index()].connecting_passengers
}

#[test]
fn passengers_connect_at_the_home_base_within_the_window() {
    let (data, mut world) = start();
    let report = advance_month(&mut world, &data, &[]);
    let ewr = data.airport_id("EWR").unwrap();
    assert!(connecting(&report) > 0);
    let mine: Vec<_> = report.connections.iter().filter(|c| c.airline == PLAYER).collect();
    assert!(!mine.is_empty());
    let rules = &data.rules.hubs;
    for c in &mine {
        assert_eq!(c.hub, ewr, "only the home base is a hub");
        assert_ne!(c.first_route, c.second_route);
        assert!(c.passengers > 0 && c.passengers <= c.demand + 1);
        assert!(
            (u32::from(rules.min_connection_minutes)..=u32::from(rules.max_connection_minutes))
                .contains(&c.average_wait_minutes),
            "{c:?}"
        );
    }
    assert_eq!(
        mine.iter().map(|c| c.passengers).sum::<u32>(),
        connecting(&report),
        "every connecting passenger is in one itinerary"
    );
    // Connections never push a segment over its seats.
    for route in &report.routes {
        for s in &route.segments {
            for c in 0..4 {
                assert!(s.boarded[c] <= s.seats[c], "{:?} segment {}", route.route, s.segment);
            }
        }
    }
}

#[test]
fn naming_a_hub_adds_connections_and_its_cost() {
    let (data, world) = start();
    let mut plain = world.clone();
    let mut hubbed = world;
    set_hub("SFO", true, &mut hubbed, &data).unwrap();
    set_hub("IAH", true, &mut hubbed, &data).unwrap();
    let a = advance_month(&mut plain, &data, &[]);
    let b = advance_month(&mut hubbed, &data, &[]);
    assert!(connecting(&b) > connecting(&a));
    let overhead = |r: &TurnReport| r.airlines[PLAYER.index()].ledger.overhead_cents;
    assert_eq!(overhead(&b) - overhead(&a), 2 * data.rules.hubs.monthly_cost_cents);
    let sfo = data.airport_id("SFO").unwrap();
    assert!(b.connections.iter().any(|c| c.airline == PLAYER && c.hub == sfo));
}

#[test]
fn hub_limits() {
    let (data, mut world) = start();
    assert_eq!(set_hub("EWR", false, &mut world, &data), Err(CommandError::HomeBaseHub));
    let max = data.rules.hubs.max_extra_hubs;
    let codes = ["SFO", "IAH", "ORD", "ATL", "LAX", "MIA", "DFW", "DEN"];
    for code in &codes[..usize::from(max)] {
        set_hub(code, true, &mut world, &data).unwrap();
    }
    assert_eq!(
        set_hub(codes[usize::from(max)], true, &mut world, &data),
        Err(CommandError::TooManyHubs { max })
    );
    set_hub("SFO", false, &mut world, &data).unwrap();
    assert_eq!(world.airlines[PLAYER.index()].hubs.len(), usize::from(max) - 1);
}

fn set_schedule(code: &str, schedule: HubSchedule, world: &mut World, data: &GameData) -> Result<(), CommandError> {
    let airport = data.airport_id(code).unwrap();
    apply(
        world,
        data,
        &Command::SetHubSchedule {
            airline: PLAYER,
            airport,
            schedule,
        },
    )
    .map(|_| ())
}

/// The scenario with every hub on one schedule.
fn start_with(schedule: HubSchedule) -> (GameData, World) {
    let (data, mut world) = start_with_schedules();
    for code in ["EWR", "SFO", "IAH"] {
        set_schedule(code, schedule, &mut world, &data).unwrap();
    }
    (data, world)
}

/// Local hours of the player's planned departures from its hubs, long-haul or not.
fn departure_minutes(world: &World, data: &GameData, is_long_haul: bool) -> Vec<i32> {
    let airline = &world.airlines[PLAYER.index()];
    let plan = plan_airline(world, data, PLAYER);
    let mut minutes = Vec::new();
    for leg in plan.rotations.values().flatten().filter(|l| l.segment == 0) {
        let route = &world.routes[leg.route.index()];
        let class = RouteClass::of(route.flown_km(), &data.rules.service.route_class);
        if airline.is_hub(route.origin()) && (class == RouteClass::LongHaul) == is_long_haul {
            let offset = utc_offset_minutes(data.airport(route.origin()));
            minutes.push((i32::from(leg.departure_minute) + offset).rem_euclid(24 * 60));
        }
    }
    minutes
}

#[test]
fn every_schedule_but_rolling_adds_connections() {
    let (data, mut rolling) = start_with(HubSchedule::Rolling);
    let few = connecting(&advance_month(&mut rolling, &data, &[]));
    for schedule in [HubSchedule::Business, HubSchedule::Connecting, HubSchedule::Gateway] {
        let (data, mut world) = start_with(schedule);
        let many = connecting(&advance_month(&mut world, &data, &[]));
        assert!(many > 2 * few, "{schedule:?}: {many} vs {few}");
    }
}

#[test]
fn departures_keep_to_their_windows() {
    let (data, world) = start_with(HubSchedule::Business);
    let hubs = &data.rules.hubs;
    // A queue for the runway may run a little past the end of a window.
    const QUEUE_MINUTES: i32 = 30;
    let share_inside = |minutes: &[i32], windows: &[[u16; 2]]| {
        let inside = minutes
            .iter()
            .filter(|&&m| {
                windows
                    .iter()
                    .any(|&[start, end]| (i32::from(start)..=i32::from(end) + QUEUE_MINUTES).contains(&m))
            })
            .count();
        inside as f64 / minutes.len() as f64
    };
    let short: Vec<[u16; 2]> = hubs
        .schedules
        .business
        .iter()
        .map(|w| [w.start_minute, w.end_minute])
        .collect();
    let inside = share_inside(&departure_minutes(&world, &data, false), &short);
    assert!(inside >= 0.85, "short-haul: {inside}");
    let long = [
        &hubs.long_haul.westbound_windows[..],
        &hubs.long_haul.overnight_windows[..],
    ]
    .concat();
    let inside = share_inside(&departure_minutes(&world, &data, true), &long);
    assert!(inside >= 0.9, "long-haul: {inside}");
}

#[test]
fn no_airport_sends_off_more_flights_at_once_than_the_limit() {
    for schedule in [HubSchedule::Rolling, HubSchedule::Business, HubSchedule::Connecting] {
        let (data, world) = start_with(schedule);
        let ops = &data.rules.ops;
        let mut slots: BTreeMap<_, u8> = BTreeMap::new();
        for leg in plan_airline(&world, &data, PLAYER).rotations.values().flatten() {
            let route = &world.routes[leg.route.index()];
            let (from, _) = route.segment_airports(usize::from(leg.segment));
            *slots
                .entry((from, leg.departure_minute / ops.departure_slot_minutes))
                .or_default() += 1;
        }
        for ((airport, slot), count) in slots {
            let limit = ops.departures_per_slot[data.airport_importance[airport.index()].tier as usize];
            assert!(count <= limit, "{schedule:?}: {count} at {airport:?} in slot {slot}");
        }
    }
}

#[test]
fn the_hub_screen_counts_departures_by_local_hour() {
    let (data, world) = start_with(HubSchedule::Business);
    let overview = hub_overview(&world, &data, PLAYER, None);
    let ewr = &overview.hubs[0];
    assert_eq!((ewr.code.as_str(), ewr.schedule), ("EWR", HubSchedule::Business));
    assert_eq!(ewr.departures_by_hour.len(), 24);
    assert!(ewr.departures_by_hour[7] > ewr.departures_by_hour[14]);
    assert_eq!(ewr.departures_by_hour[..6].iter().sum::<u32>(), 0, "night curfew");
    assert!(overview.candidates.iter().all(|c| c.departures_by_hour.is_empty()));
}

#[test]
fn schedules_need_a_hub() {
    let (data, mut world) = start();
    let ord = data.airport_id("ORD").unwrap();
    assert_eq!(
        set_schedule("ORD", HubSchedule::Business, &mut world, &data),
        Err(CommandError::NotAHub(ord))
    );
    set_hub("ORD", true, &mut world, &data).unwrap();
    set_schedule("ORD", HubSchedule::Business, &mut world, &data).unwrap();
    assert_eq!(
        world.airlines[PLAYER.index()].hub_schedule_at(ord),
        HubSchedule::Business
    );
    // Removing the hub drops its schedule.
    set_hub("ORD", false, &mut world, &data).unwrap();
    assert!(world.airlines[PLAYER.index()].hub_schedules.is_empty());
}

#[test]
fn a_command_queued_by_an_older_version_still_reads() {
    let old = r#"{"type":"set_hub_waves","airline":0,"airport":1,"waves":4}"#;
    let command: Command = serde_json::from_str(old).unwrap();
    assert!(matches!(
        command,
        Command::SetHubSchedule {
            schedule: HubSchedule::Connecting,
            ..
        }
    ));
}

#[test]
fn a_world_saved_with_wave_counts_still_reads() {
    let (_, world) = start_with(HubSchedule::Connecting);
    let text = serde_json::to_string(&world)
        .unwrap()
        .replace("\"hub_schedules\"", "\"hub_waves\"")
        .replace("\"schedule\":\"connecting\"", "\"waves\":4");
    assert!(text.contains("\"waves\":4"));
    let read: World = serde_json::from_str(&text).unwrap();
    assert_eq!(read, world);
}
