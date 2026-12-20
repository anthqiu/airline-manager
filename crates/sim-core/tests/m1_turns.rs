//! Integration tests of the M1 turn pipeline on the real base data and the
//! `m1_europe` scenario.
//!
//! * Determinism: 60 turns give the recorded final state hash on every
//!   platform (CI runs this test on each target).
//! * Bookkeeping invariant: every month the change in cash equals revenue
//!   minus cash costs plus net borrowing.
//! * Snapshots of the airline results, so any change in the numbers is
//!   reviewed (`cargo insta review`).
//! * Command validation on a live world.
//!
//! If you change data files or simulation maths on purpose, update
//! `EXPECTED_FINAL_HASH` and the snapshots and say why in the PR.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use proptest::prelude::*;
use sim_core::command::{Command, CommandError, apply, fare_band, validate};
use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::{AircraftId, RouteId};
use sim_core::report::{CommandOutcome, TurnReport};
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::turn::advance_month;
use sim_core::world::{AircraftStatus, World};

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const SCENARIO_TOML: &str = include_str!("../../../data/scenarios/m1_europe.toml");

/// Final state hash after 60 turns of `m1_europe` with its default seed.
const EXPECTED_FINAL_HASH: &str = "381012c2000ca77655306b8f5999ce37684e8e9948218a0554c30cf8d4385baf";

fn data() -> &'static GameData {
    static DATA: OnceLock<GameData> = OnceLock::new();
    DATA.get_or_init(|| GameData::load(&SOURCES).unwrap())
}

fn scenario() -> Scenario {
    Scenario::from_toml("m1_europe.toml", SCENARIO_TOML).unwrap()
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
    // The script opened two routes and closed one; the leased N150 arrived.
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
    let t72 = data.aircraft_type_id("T72").unwrap();
    let n180 = data.aircraft_type_id("N180").unwrap();
    let open = |origin: &str, destination: &str, aircraft_type, weekly_round_trips| Command::OpenRoute {
        airline: PLAYER,
        origin: id(origin),
        destination: id(destination),
        aircraft_type,
        weekly_round_trips,
        base_fare_cents: None,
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
    // The N180 pool is nearly full: another 40 weekly round trips do not fit.
    assert!(matches!(
        validate(&world, data, &open("BER", "OSL", n180, 40)),
        Err(CommandError::PoolOverCapacity { .. })
    ));
    assert!(validate(&world, data, &open("BER", "OSL", n180, 2)).is_ok());
    // Two London airports serve the same city.
    assert_eq!(
        validate(&world, data, &open("LHR", "LGW", n180, 1)),
        Err(CommandError::SameCity)
    );

    let route = RouteId(0);
    let (_, min, max) = fare_band(world.routes[0].distance_km, data);
    assert!(
        validate(
            &world,
            data,
            &Command::SetBaseFare {
                route,
                base_fare_cents: max
            }
        )
        .is_ok()
    );
    assert!(matches!(
        validate(
            &world,
            data,
            &Command::SetBaseFare {
                route,
                base_fare_cents: min - 1
            }
        ),
        Err(CommandError::FareOutOfBand { .. })
    ));
}

#[test]
fn returning_a_lease_early_costs_a_penalty_and_frees_capacity_only_if_unused() {
    let data = data();
    let mut world = scenario().build_world(data, 1).unwrap();
    // Aircraft 0 is a leased N180; the N180 pool needs all five aircraft.
    let ret = Command::ReturnAircraft {
        aircraft: AircraftId(0),
    };
    assert!(matches!(
        validate(&world, data, &ret),
        Err(CommandError::PoolOverCapacity { .. })
    ));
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
    // Closing Berlin-Lisbon frees enough pool time to return one N180.
    let lisbon = world
        .routes
        .iter()
        .find(|r| data.airport(r.destination).iata_code == "LIS")
        .unwrap()
        .id;
    apply(&mut world, data, &Command::CloseRoute { route: lisbon }).unwrap();
    let applied = apply(&mut world, data, &ret).unwrap();
    assert_eq!(applied.charges.len(), 1);
    assert_eq!(world.aircraft[0].status, AircraftStatus::Gone);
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
            for route in world.routes.iter().filter(|r| r.is_open) {
                let (_, min, max) = fare_band(route.distance_km, data);
                commands.push(Command::SetBaseFare {
                    route: route.id,
                    base_fare_cents: min + (max - min) * i64::from(step) / 100,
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
                for d in &route.directions {
                    prop_assert!(d.settlement.boarded <= d.seats * d.departures);
                    let authorized = (f64::from(d.seats) * (1.0 + f64::from(overbooking_bp) / 10000.0)
                        * f64::from(d.departures)).floor() as u32;
                    prop_assert!(d.settlement.sold_total() <= authorized);
                }
            }
        }
    }
}
