//! Hubs and connecting itineraries on the `us_east_hubs` scenario, whose
//! player airline has its home base at Newark.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use sim_core::command::{Command, CommandError, apply};
use sim_core::game_data::{DataSources, GameData};
use sim_core::report::TurnReport;
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::schedule::utc_offset_minutes;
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

/// The scenario as it starts: three hubs with waves and a fleet sized for them.
fn start_with_waves() -> (GameData, World) {
    let data = GameData::load(&SOURCES).unwrap();
    let scenario = Scenario::from_toml("us_east_hubs.toml", SCENARIO_TOML).unwrap();
    let world = scenario.build_world(&data, scenario.seed).unwrap();
    (data, world)
}

/// The scenario's network with the home base as its only hub and no waves,
/// so each test names what it needs.
fn start() -> (GameData, World) {
    let (data, mut world) = start_with_waves();
    let airline = &mut world.airlines[PLAYER.index()];
    airline.hubs.clear();
    airline.hub_waves.clear();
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

fn set_waves(code: &str, waves: u8, world: &mut World, data: &GameData) -> Result<(), CommandError> {
    let airport = data.airport_id(code).unwrap();
    apply(
        world,
        data,
        &Command::SetHubWaves {
            airline: PLAYER,
            airport,
            waves,
        },
    )
    .map(|_| ())
}

#[test]
fn waves_time_hub_departures_and_add_connections() {
    let (data, mut waved) = start_with_waves();
    let mut plain = waved.clone();
    plain.airlines[PLAYER.index()].hub_waves.clear();
    let a = advance_month(&mut plain, &data, &[]);
    let b = advance_month(&mut waved, &data, &[]);
    assert!(
        connecting(&b) > 2 * connecting(&a),
        "{} vs {}",
        connecting(&b),
        connecting(&a)
    );

    // Most round trips from Newark leave at one of the wave times (local).
    // Long-haul flights are left out: they wait for the night curfew at
    // their destination to end.
    let ewr = data.airport_id("EWR").unwrap();
    let rules = &data.rules.hubs;
    let count = u16::from(waved.airlines[PLAYER.index()].waves_at(ewr));
    let step = (rules.last_wave_minute - rules.first_wave_minute) / (count - 1);
    let waves: Vec<i32> = (0..count)
        .map(|k| i32::from(rules.first_wave_minute + k * step))
        .collect();
    let offset = utc_offset_minutes(data.airport(ewr));
    let (mut on_wave, mut total) = (0, 0);
    for aircraft in waved.aircraft.iter().filter(|a| a.airline == PLAYER) {
        for leg in aircraft.rotation.iter().filter(|l| l.segment == 0) {
            let route = &waved.routes[leg.route.index()];
            let class = RouteClass::of(route.flown_km(), &data.rules.service.route_class);
            if route.origin() != ewr || class == RouteClass::LongHaul {
                continue;
            }
            total += 1;
            let local = (i32::from(leg.departure_minute) + offset).rem_euclid(24 * 60);
            if waves.contains(&local) {
                on_wave += 1;
            }
        }
    }
    assert!(total > 0 && on_wave * 10 >= total * 9, "{on_wave} of {total} on a wave");
}

#[test]
fn waves_need_a_hub_and_a_sane_count() {
    let (data, mut world) = start();
    let max = data.rules.hubs.max_waves;
    assert_eq!(
        set_waves("EWR", max + 1, &mut world, &data),
        Err(CommandError::TooManyWaves { max })
    );
    let ord = data.airport_id("ORD").unwrap();
    assert_eq!(set_waves("ORD", 2, &mut world, &data), Err(CommandError::NotAHub(ord)));
    set_hub("ORD", true, &mut world, &data).unwrap();
    set_waves("ORD", 2, &mut world, &data).unwrap();
    assert_eq!(world.airlines[PLAYER.index()].waves_at(ord), 2);
    // Removing the hub drops its waves.
    set_hub("ORD", false, &mut world, &data).unwrap();
    assert!(world.airlines[PLAYER.index()].hub_waves.is_empty());
}
