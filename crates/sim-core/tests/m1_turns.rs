//! Integration tests of the M1 turn pipeline on the real base data and the
//! `europe_test` fixture (`tests/fixtures/europe_test.toml`), a small
//! hand-made network whose size the assertions below depend on.
//!
//! * Determinism: 60 turns give the recorded final state hash on every
//!   platform (CI runs this test on each target).
//! * Bookkeeping invariant: every month the change in cash equals revenue
//!   minus cash costs plus net borrowing.
//! * Snapshots of the airline results, so any change in the numbers is
//!   reviewed (`cargo insta review`).
//! * Scheduling: every rotation the planner builds passes the hard
//!   constraints, and manual rotations work alongside it.
//! * Command validation on a live world.
//!
//! If you change data files or simulation maths on purpose, update
//! `EXPECTED_FINAL_HASH` and the snapshots and say why in the PR.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use proptest::prelude::*;
use sim_core::command::{Command, CommandError, apply, fare_level_band, validate};
use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::{AircraftId, AircraftTypeId, RouteId};
use sim_core::report::{CommandOutcome, TurnEvent, TurnReport};
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::schedule::{
    MINUTES_PER_DAY, RotationError, RotationLeg, RotationMode, check_rotation, segment_block_minutes,
};
use sim_core::turn::advance_month;
use sim_core::world::{AircraftStatus, Route, RouteAssignment, World};

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const SCENARIO_TOML: &str = include_str!("fixtures/europe_test.toml");

/// Final state hash after 60 turns of `europe_test` with its default seed.
const EXPECTED_FINAL_HASH: &str = "c7ea2242e8992d7101d4de9b474c1f2caab481cad499d1bbaa8b37977456f28e";

fn data() -> &'static GameData {
    static DATA: OnceLock<GameData> = OnceLock::new();
    DATA.get_or_init(|| GameData::load(&SOURCES).unwrap())
}

fn scenario() -> Scenario {
    Scenario::from_toml("europe_test.toml", SCENARIO_TOML).unwrap()
}

/// Runs the scenario with its script, returning the world and every report.
fn run(seed: u64, turns: u32) -> (World, Vec<TurnReport>) {
    let scenario = scenario();
    let data = data();
    let mut world = scenario.build_world(data, seed).unwrap();
    let mut reports = Vec::new();
    for _ in 0..turns {
        let commands = scenario.commands_for_turn(&world, data).unwrap();
        reports.push(advance_month(&mut world, data, &commands));
    }
    (world, reports)
}

#[test]
fn sixty_turns_match_the_recorded_hash() {
    let scenario = scenario();
    let (world, reports) = run(scenario.seed, 60);
    assert_eq!(reports.len(), 60);
    assert_eq!((reports[59].date.year, reports[59].date.month), (5, 12));
    assert_eq!(world.state_hash().to_hex(), EXPECTED_FINAL_HASH);
}

#[test]
fn same_seed_same_result_and_other_seed_differs() {
    let (a, _) = run(7, 6);
    let (b, _) = run(7, 6);
    let (c, _) = run(8, 6);
    assert_eq!(a, b);
    assert_eq!(a.state_hash(), b.state_hash());
    assert_ne!(a.state_hash(), c.state_hash());
}

#[test]
fn every_scripted_command_is_applied_and_the_airline_survives() {
    let (world, reports) = run(scenario().seed, 60);
    for report in &reports {
        for outcome in &report.commands {
            assert!(
                matches!(outcome, CommandOutcome::Applied { .. }),
                "{}: {outcome:?}",
                report.date
            );
        }
    }
    assert!(!world.airlines[PLAYER.index()].bankrupt);
    // The script opened two routes and closed one; the leased A19N arrived.
    assert_eq!(world.routes.len(), 20);
    assert_eq!(world.routes.iter().filter(|r| r.is_open).count(), 19);
    assert_eq!(world.aircraft.last().unwrap().status, AircraftStatus::Active);
}

#[test]
fn cash_moves_by_exactly_the_cash_flow() {
    let scenario = scenario();
    let data = data();
    let mut world = scenario.build_world(data, 3).unwrap();
    for _ in 0..24 {
        let before = world.airlines[PLAYER.index()].cash_cents;
        let commands = scenario.commands_for_turn(&world, data).unwrap();
        let report = advance_month(&mut world, data, &commands);
        let a = &report.airlines[PLAYER.index()];
        assert_eq!(a.cash_cents - before, a.ledger.cash_flow() + a.net_borrowing_cents);
        assert_eq!(a.ledger.profit(), a.ledger.revenue() - a.ledger.costs());
        assert!(a.passenger_km <= a.seat_km);
    }
}

#[test]
fn airline_results_snapshot() {
    let (_, reports) = run(scenario().seed, 13);
    // Turn 1 (established network), turn 12 (December) and turn 13 (new route opens).
    let picked: Vec<_> = [0usize, 11, 12]
        .iter()
        .map(|&i| (reports[i].date, &reports[i].airlines, &reports[i].events))
        .collect();
    insta::assert_json_snapshot!(picked);
}

#[test]
fn commands_are_validated_against_the_rules() {
    let data = data();
    let world = scenario().build_world(data, 1).unwrap();
    let id = |code: &str| data.airport_id(code).unwrap();
    let t72 = data.aircraft_type_id("AT76").unwrap();
    let n180 = data.aircraft_type_id("A20N").unwrap();
    let open =
        |origin: &str, destination: &str, aircraft_type: AircraftTypeId, weekly_round_trips| Command::OpenRoute {
            airline: PLAYER,
            stops: vec![id(origin), id(destination)],
            assignments: vec![RouteAssignment {
                config: world
                    .aircraft
                    .iter()
                    .find(|a| a.aircraft_type == aircraft_type)
                    .unwrap()
                    .config(),
                weekly_round_trips,
                seasonal: None,
                fare_factor_bp: None,
            }],
            fare_levels_bp: None,
            service_preset: None,
        };

    // Berlin-Lisbon is already flown.
    assert!(matches!(
        validate(&world, data, &open("BER", "LIS", t72, 1)),
        Err(CommandError::DuplicateRoute(_))
    ));
    // Hamburg-Lisbon is about 2200 km, beyond the turboprop's 1500 km range.
    assert!(matches!(
        validate(&world, data, &open("HAM", "LIS", t72, 1)),
        Err(CommandError::OutOfRange { .. })
    ));
    // The A20N fleet is nearly full: another 40 weekly round trips do not fit.
    assert!(matches!(
        validate(&world, data, &open("BER", "OSL", n180, 40)),
        Err(CommandError::NotEnoughAircraft { .. })
    ));
    assert!(validate(&world, data, &open("BER", "OSL", n180, 2)).is_ok());
    // Two London airports serve the same city.
    assert_eq!(
        validate(&world, data, &open("LHR", "LGW", n180, 1)),
        Err(CommandError::SameCity)
    );

    let route = RouteId(0);
    let (min, max) = fare_level_band(data);
    assert!(
        validate(
            &world,
            data,
            &Command::SetFareLevels {
                route,
                fare_levels_bp: [max; 4],
            }
        )
        .is_ok()
    );
    assert!(matches!(
        validate(
            &world,
            data,
            &Command::SetFareLevels {
                route,
                fare_levels_bp: [min - 1; 4],
            }
        ),
        Err(CommandError::FareLevelOutOfBand { .. })
    ));
}

#[test]
fn returning_a_lease_early_costs_a_penalty_unless_the_routes_need_the_aircraft() {
    let data = data();
    let mut world = scenario().build_world(data, 1).unwrap();
    // Owned aircraft (the N150s) cannot be returned.
    assert_eq!(
        validate(
            &world,
            data,
            &Command::ReturnAircraft {
                aircraft: AircraftId(5)
            }
        ),
        Err(CommandError::NotReturnable(AircraftId(5)))
    );
    // Aircraft 0 and 1 are leased N180s. The A20N routes fit on four of the
    // five aircraft, so one can go back early, for a penalty.
    let applied = apply(
        &mut world,
        data,
        &Command::ReturnAircraft {
            aircraft: AircraftId(0),
        },
    )
    .unwrap();
    assert_eq!(applied.charges.len(), 1);
    assert_eq!(world.aircraft[0].status, AircraftStatus::Gone);
    // A second one is needed.
    assert!(matches!(
        validate(
            &world,
            data,
            &Command::ReturnAircraft {
                aircraft: AircraftId(1)
            }
        ),
        Err(CommandError::NotEnoughAircraft { .. })
    ));
}

#[test]
fn every_rotation_meets_the_hard_constraints_and_all_trips_are_flown() {
    let data = data();
    let scenario = scenario();
    let mut world = scenario.build_world(data, 7).unwrap();
    for _ in 0..36 {
        let commands = scenario.commands_for_turn(&world, data).unwrap();
        let report = advance_month(&mut world, data, &commands);
        // The small fleet has no spares, so trips are only left out while
        // aircraft are in the hangar for a check.
        let in_check = world
            .aircraft
            .iter()
            .any(|a| matches!(a.status, AircraftStatus::Maintenance { .. }));
        let short: Vec<RouteId> = report
            .events
            .iter()
            .filter_map(|e| match e {
                TurnEvent::TripsNotScheduled { route, .. } => Some(*route),
                _ => None,
            })
            .collect();
        assert!(short.is_empty() || in_check, "{}: {:?}", report.date, report.events);
        for aircraft in world.aircraft.iter().filter(|a| !a.rotation.is_empty()) {
            let checked = check_rotation(&world, data, aircraft, &aircraft.rotation);
            assert_eq!(
                checked.as_ref(),
                Ok(&aircraft.rotation),
                "{:?} in {}",
                aircraft.id,
                report.date
            );
        }
        for route in report.routes.iter().filter(|r| !short.contains(&r.route)) {
            let expected = expected_departures(&world.routes[route.route.index()], report.date.days());
            for segment in &route.segments {
                assert_eq!(segment.departures, expected, "{:?}", route.route);
            }
        }
    }
}

/// Departures per segment in a month of `days` days: every configuration
/// flies its weekly round trips spread over the month.
fn expected_departures(route: &Route, days: u32) -> u32 {
    route
        .assignments
        .iter()
        .map(|a| (u32::from(a.weekly_round_trips) * days + 3) / 7)
        .sum()
}

/// A Berlin-Amsterdam round trip every day, leaving Berlin at 07:00 local time (06:00 UTC).
fn daily_amsterdam_rotation(world: &World) -> (RouteId, Vec<RotationLeg>) {
    let data = data();
    let route = world
        .routes
        .iter()
        .find(|r| data.airport(r.destination()).iata_code == "AMS")
        .unwrap();
    let aircraft_type = data.aircraft_type(route.assignments[0].config.aircraft_type);
    let block = segment_block_minutes(route, 0, aircraft_type, data) as u16;
    let turnaround = aircraft_type.min_turnaround_minutes as u16;
    let mut legs = Vec::new();
    for day in 0..7u16 {
        let out = day * MINUTES_PER_DAY as u16 + 360;
        legs.push(RotationLeg {
            route: route.id,
            segment: 0,
            departure_minute: out,
        });
        legs.push(RotationLeg {
            route: route.id,
            segment: 1,
            departure_minute: out + block + turnaround,
        });
    }
    (route.id, legs)
}

#[test]
fn manual_rotations_fly_alongside_the_planner() {
    let data = data();
    let mut world = scenario().build_world(data, 1).unwrap();
    // Aircraft 0 is an A20N, the type that flies Berlin-Amsterdam; the A20N
    // fleet has time to spare, so one aircraft can be dedicated to it.
    let aircraft = AircraftId(0);
    let (amsterdam, legs) = daily_amsterdam_rotation(&world);
    apply(
        &mut world,
        data,
        &Command::SetRotation {
            aircraft,
            legs: legs.clone(),
        },
    )
    .unwrap();
    assert_eq!(world.aircraft[0].rotation_mode, RotationMode::Manual);

    let report = advance_month(&mut world, data, &[]);
    assert!(
        report
            .events
            .iter()
            .all(|e| !matches!(e, TurnEvent::TripsNotScheduled { .. }))
    );
    // The manual aircraft flies exactly its legs; the planner flew the other 7 weekly round trips.
    let mut sorted = legs;
    sorted.sort();
    assert_eq!(world.aircraft[0].rotation, sorted);
    let amsterdam_report = report.routes.iter().find(|r| r.route == amsterdam).unwrap();
    let target = world.routes[amsterdam.index()].weekly_round_trips();
    assert_eq!(
        amsterdam_report.segments[0].departures,
        expected_departures(&world.routes[amsterdam.index()], report.date.days())
    );
    let auto_amsterdam_legs: usize = world
        .aircraft
        .iter()
        .filter(|a| a.rotation_mode == RotationMode::Auto)
        .map(|a| a.rotation.iter().filter(|l| l.route == amsterdam).count())
        .sum();
    assert_eq!(auto_amsterdam_legs, 2 * (target as usize - 7));

    // Closing the route hands the aircraft back to the planner.
    apply(&mut world, data, &Command::CloseRoute { route: amsterdam }).unwrap();
    assert_eq!(world.aircraft[0].rotation_mode, RotationMode::Auto);
    assert!(world.aircraft[0].rotation.is_empty());
}

#[test]
fn manual_rotations_are_checked() {
    let data = data();
    let world = scenario().build_world(data, 1).unwrap();
    let aircraft = AircraftId(0);
    let (amsterdam, mut legs) = daily_amsterdam_rotation(&world);
    let set = |legs: &[RotationLeg]| {
        validate(
            &world,
            data,
            &Command::SetRotation {
                aircraft,
                legs: legs.to_vec(),
            },
        )
    };
    assert!(set(&legs).is_ok());

    // 01:00 UTC is 02:00 in Berlin, inside the night curfew.
    let mut night = legs.clone();
    night[0].departure_minute = 60;
    night[1].departure_minute = 60 + 120;
    assert!(matches!(
        set(&night),
        Err(CommandError::InvalidRotation(RotationError::Curfew { .. }))
    ));

    // Dropping a return leg leaves the aircraft in Amsterdam for the next departure from Berlin.
    let mut broken = legs.clone();
    broken.remove(1);
    assert!(matches!(
        set(&broken),
        Err(CommandError::InvalidRotation(RotationError::NotConnected { .. }))
    ));

    // A return leg that leaves before the turnaround is done.
    let route = &world.routes[amsterdam.index()];
    let block = segment_block_minutes(
        route,
        0,
        data.aircraft_type(route.assignments[0].config.aircraft_type),
        data,
    ) as u16;
    legs[1].departure_minute = legs[0].departure_minute + block + 5;
    assert!(matches!(
        set(&legs),
        Err(CommandError::InvalidRotation(RotationError::TurnaroundTooShort { .. }))
    ));

    // Berlin-Vienna is flown by the A19N, not this A20N.
    let vienna = world
        .routes
        .iter()
        .find(|r| data.airport(r.destination()).iata_code == "VIE")
        .unwrap()
        .id;
    let wrong_type = [RotationLeg {
        route: vienna,
        segment: 0,
        departure_minute: 400,
    }];
    assert!(matches!(
        set(&wrong_type),
        Err(CommandError::InvalidRotation(RotationError::WrongConfiguration { .. }))
    ));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Cash follows the ledger whatever fares and overbooking the player sets.
    #[test]
    fn cash_delta_equals_cash_flow_under_random_pricing(
        seed in any::<u64>(),
        fare_steps in proptest::collection::vec(0u32..=100, 3),
        overbooking_bp in 0u16..=1000,
        protection_bp in 0u16..=10000,
    ) {
        let data = data();
        let mut world = scenario().build_world(data, seed).unwrap();
        for step in fare_steps {
            let mut commands = Vec::new();
            let (min, max) = fare_level_band(data);
            for route in world.routes.iter().filter(|r| r.is_open) {
                commands.push(Command::SetFareLevels {
                    route: route.id,
                    fare_levels_bp: [min + ((u32::from(max - min) * step) / 100) as u16; 4],
                });
                commands.push(Command::SetOverbooking { route: route.id, overbooking_bp });
                commands.push(Command::SetProtection { route: route.id, protection_bp });
            }
            let before = world.airlines[PLAYER.index()].cash_cents;
            let report = advance_month(&mut world, data, &commands);
            let all_applied = report.commands.iter().all(|c| matches!(c, CommandOutcome::Applied { .. }));
            prop_assert!(all_applied);
            let a = &report.airlines[PLAYER.index()];
            prop_assert_eq!(a.cash_cents - before, a.ledger.cash_flow() + a.net_borrowing_cents);
            for route in &report.routes {
                for s in &route.segments {
                    for class in 0..4 {
                        prop_assert!(s.boarded[class] <= s.seats[class]);
                    }
                    let economy_authorized =
                        (f64::from(s.seats[3]) * (1.0 + f64::from(overbooking_bp) / 10000.0)).floor() as u32;
                    let economy_sold: u32 = route
                        .markets
                        .iter()
                        .filter(|m| m.direction == route_direction(s.segment, route.stops.len()))
                        .map(|m| m.economy.sold_total())
                        .sum();
                    if route.stops.len() == 2 {
                        prop_assert!(economy_sold <= economy_authorized);
                    }
                }
            }
        }
    }
}

/// Direction of a segment of a route with `stops` airports.
fn route_direction(segment: u8, stops: usize) -> sim_core::schedule::Direction {
    if usize::from(segment) < stops - 1 {
        sim_core::schedule::Direction::Out
    } else {
        sim_core::schedule::Direction::Back
    }
}
