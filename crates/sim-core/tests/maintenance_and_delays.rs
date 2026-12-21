//! Integration tests of C and D checks (stage 4) and delays, technical
//! failures and cancellations (stage 8), on the real base data and the
//! `europe_test` fixture.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use sim_core::command::{Command, CommandError, apply};
use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::AircraftId;
use sim_core::maintenance::{CheckKind, UNSCHEDULED, schedule_unknown_checks};
use sim_core::report::{TurnEvent, TurnReport};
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
const SCENARIO_TOML: &str = include_str!("fixtures/europe_test.toml");

fn data() -> &'static GameData {
    static DATA: OnceLock<GameData> = OnceLock::new();
    DATA.get_or_init(|| GameData::load(&SOURCES).unwrap())
}

fn world(data: &GameData) -> World {
    Scenario::from_toml("europe_test.toml", SCENARIO_TOML)
        .unwrap()
        .build_world(data, 11)
        .unwrap()
}

/// Plays `turns` months without commands.
fn play(world: &mut World, data: &GameData, turns: u32) -> Vec<TurnReport> {
    (0..turns).map(|_| advance_month(world, data, &[])).collect()
}

#[test]
fn an_aircraft_goes_through_its_c_check_when_due_and_pays_for_it() {
    let data = data();
    let mut world = world(data);
    let rules = &data.rules.maintenance;
    let (id, due) = world
        .aircraft
        .iter()
        .filter(|a| a.next_c_check_turn + rules.c_check_interval_turns < a.next_d_check_turn)
        .map(|a| (a.id, a.next_c_check_turn))
        .min_by_key(|&(_, due)| due)
        .unwrap();
    let start = world.date.turn_index();
    let reports = play(&mut world, data, due - start + rules.c_check_downtime_turns + 1);

    let announced = &reports[(due - start - rules.warning_turns) as usize];
    assert!(
        announced
            .events
            .iter()
            .any(|e| matches!(e, TurnEvent::CheckAnnounced { aircraft, check: CheckKind::C, .. } if *aircraft == id))
    );
    let month = &reports[(due - start) as usize];
    let cost = month
        .events
        .iter()
        .find_map(|e| match e {
            TurnEvent::CheckStarted {
                aircraft,
                check: CheckKind::C,
                cents,
                ..
            } if *aircraft == id => Some(*cents),
            _ => None,
        })
        .unwrap();
    assert!(cost > 0);
    assert!(month.airlines[PLAYER.index()].ledger.checks_cents >= cost);
    let back = &reports[(due - start + rules.c_check_downtime_turns) as usize];
    assert!(
        back.events
            .iter()
            .any(|e| matches!(e, TurnEvent::CheckDone { aircraft, .. } if *aircraft == id))
    );
    let aircraft = &world.aircraft[id.index()];
    assert_eq!(aircraft.status, AircraftStatus::Active);
    assert_eq!(aircraft.next_c_check_turn, due + rules.c_check_interval_turns);
}

#[test]
fn an_aircraft_due_for_a_check_cannot_fly_that_month() {
    let data = data();
    let mut world = world(data);
    let a = &mut world.aircraft[0];
    a.next_c_check_turn = world.date.turn_index();
    assert!(!world.aircraft[0].is_available_at(world.date.turn_index()));
    let report = advance_month(&mut world, data, &[]);
    assert!(matches!(
        world.aircraft[0].status,
        AircraftStatus::Maintenance {
            check: CheckKind::C,
            ..
        }
    ));
    assert!(world.aircraft[0].rotation.is_empty());
    assert!(report.airlines[PLAYER.index()].ledger.checks_cents > 0);
}

#[test]
fn a_check_can_be_brought_forward_and_restarts_its_interval() {
    let data = data();
    let mut world = world(data);
    let now = world.date.turn_index();
    let id = AircraftId(0);
    apply(
        &mut world,
        data,
        &Command::StartCheck {
            aircraft: id,
            check: CheckKind::D,
        },
    )
    .unwrap();
    // Already due: a second request for the same aircraft is refused.
    assert_eq!(
        apply(
            &mut world,
            data,
            &Command::StartCheck {
                aircraft: id,
                check: CheckKind::C,
            },
        ),
        Err(CommandError::NotCheckable(id))
    );
    advance_month(&mut world, data, &[]);
    let a = &world.aircraft[id.index()];
    let rules = &data.rules.maintenance;
    assert_eq!(
        a.status,
        AircraftStatus::Maintenance {
            check: CheckKind::D,
            return_turn: now + rules.d_check_downtime_turns,
        }
    );
    assert_eq!(a.next_d_check_turn, now + rules.d_check_interval_turns);
    assert_eq!(a.next_c_check_turn, now + rules.c_check_interval_turns);
}

#[test]
fn checks_left_unscheduled_by_an_old_save_are_spread_over_the_interval() {
    let data = data();
    let mut world = world(data);
    for a in &mut world.aircraft {
        a.next_c_check_turn = UNSCHEDULED;
        a.next_d_check_turn = UNSCHEDULED;
    }
    schedule_unknown_checks(&mut world, &data.rules.maintenance);
    let now = world.date.turn_index();
    let mut starts: Vec<u32> = world.aircraft.iter().map(|a| a.next_c_check_turn).collect();
    assert!(
        starts
            .iter()
            .all(|&t| t > now && t <= now + 2 * data.rules.maintenance.c_check_interval_turns)
    );
    starts.sort_unstable();
    starts.dedup();
    assert!(starts.len() > 1, "all aircraft would go into the hangar together");
}

#[test]
fn a_turnaround_buffer_improves_punctuality() {
    let data = data();
    let on_time = |buffer: u16| {
        let mut world = world(data);
        world.airlines[PLAYER.index()].turnaround_buffer_minutes = buffer;
        let reports = play(&mut world, data, 6);
        let (scheduled, on_time) = reports.iter().fold((0u32, 0u32), |(s, o), r| {
            let a = &r.airlines[PLAYER.index()];
            (s + a.flights_scheduled, o + a.flights_on_time)
        });
        f64::from(on_time) / f64::from(scheduled)
    };
    let tight = on_time(0);
    let loose = on_time(45);
    assert!(loose > tight, "buffer 45: {loose}, none: {tight}");
    eprintln!("on time: buffer 45 {loose}, none {tight}");
    assert!((0.6..0.95).contains(&tight), "on time without buffer: {tight}");
}

#[test]
fn the_buffer_is_limited_by_the_rules() {
    let data = data();
    let mut world = world(data);
    let max_minutes = data.rules.operations.max_turnaround_buffer_minutes;
    assert_eq!(
        apply(
            &mut world,
            data,
            &Command::SetTurnaroundBuffer {
                airline: PLAYER,
                minutes: max_minutes + 1,
            },
        ),
        Err(CommandError::BufferTooLong { max_minutes })
    );
    apply(
        &mut world,
        data,
        &Command::SetTurnaroundBuffer {
            airline: PLAYER,
            minutes: max_minutes,
        },
    )
    .unwrap();
    assert_eq!(world.airlines[PLAYER.index()].turnaround_buffer_minutes, max_minutes);
}

#[test]
fn without_delays_or_failures_every_flight_is_on_time_and_free_of_disruption_costs() {
    let mut data = GameData::load(&SOURCES).unwrap();
    data.rules.operations.primary_delay_probability = 0.0;
    data.rules.operations.technical_failure_probability = 0.0;
    data.rules.operations.technical_failure_per_year = 0.0;
    let mut world = world(&data);
    // A storm or a strike would cancel flights.
    world.settings.random_events = sim_core::events::EventFrequency::Off;
    for report in play(&mut world, &data, 3) {
        let a = &report.airlines[PLAYER.index()];
        assert!(a.flights_scheduled > 0);
        assert_eq!(a.flights_on_time, a.flights_scheduled);
        assert_eq!(a.flights_cancelled, 0);
        assert_eq!(a.ledger.disruption_cents, 0);
        for route in &report.routes {
            assert_eq!(route.flights_on_time, route.flights_scheduled);
        }
    }
}

#[test]
fn delays_cost_money_and_service_score() {
    let data = data();
    let mut calm_data = GameData::load(&SOURCES).unwrap();
    calm_data.rules.operations.primary_delay_probability = 0.0;
    calm_data.rules.operations.technical_failure_probability = 0.0;
    calm_data.rules.operations.technical_failure_per_year = 0.0;
    let mut stormy_data = GameData::load(&SOURCES).unwrap();
    stormy_data.rules.operations.primary_delay_probability = 0.6;
    let mut calm = world(&calm_data);
    let mut stormy = world(&stormy_data);
    let calm_report = advance_month(&mut calm, &calm_data, &[]);
    let stormy_report = advance_month(&mut stormy, &stormy_data, &[]);
    let (c, s) = (
        &calm_report.airlines[PLAYER.index()],
        &stormy_report.airlines[PLAYER.index()],
    );
    assert!(s.flights_on_time < c.flights_on_time);
    assert!(s.ledger.disruption_cents > 0);
    assert!(
        s.service_score < c.service_score,
        "{} vs {}",
        s.service_score,
        c.service_score
    );
    // The default data has delays too.
    let mut normal = world(data);
    let report = advance_month(&mut normal, data, &[]);
    assert!(report.airlines[PLAYER.index()].flights_on_time < report.airlines[PLAYER.index()].flights_scheduled);
}
