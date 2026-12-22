//! Random events (stage 3) on the `europe_test` fixture: closures cancel
//! flights without hurting reputation, epidemics cut demand and fade, fuel
//! shocks lift the fuel index, and turning events off changes nothing else.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use sim_core::events::{EventFrequency, EventKind};
use sim_core::game_data::{DataSources, GameData};
use sim_core::report::{TurnEvent, TurnReport};
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::turn::advance_month;
use sim_core::world::World;

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const SCENARIO_TOML: &str = include_str!("fixtures/europe_test.toml");

/// Base data with every event chance zero; tests turn on the one they need.
fn quiet_data() -> GameData {
    let mut data = GameData::load(&SOURCES).unwrap();
    let e = &mut data.rules.events;
    e.weather.chance = 0.0;
    e.strike.chance = 0.0;
    e.ash.chance = 0.0;
    e.epidemic.chance = 0.0;
    e.pandemic.chance = 0.0;
    e.fuel_shock_chance = 0.0;
    data
}

fn world(data: &GameData, frequency: EventFrequency) -> World {
    let mut world = Scenario::from_toml("europe_test.toml", SCENARIO_TOML)
        .unwrap()
        .build_world(data, 11)
        .unwrap();
    world.settings.random_events = frequency;
    world
}

fn play(world: &mut World, data: &GameData, turns: u32) -> Vec<TurnReport> {
    (0..turns).map(|_| advance_month(world, data, &[])).collect()
}

fn started(report: &TurnReport) -> Vec<EventKind> {
    report
        .events
        .iter()
        .filter_map(|e| match e {
            TurnEvent::EventStarted { event } => Some(event.kind),
            _ => None,
        })
        .collect()
}

#[test]
fn a_month_long_storm_everywhere_cancels_flights_but_not_reputation() {
    let mut data = quiet_data();
    data.rules.events.weather.chance = 1.0;
    data.rules.events.weather.days = [28, 28];
    data.rules.events.weather.cancel_share = [1.0, 1.0];
    let mut stormy = world(&data, EventFrequency::Normal);
    let mut calm = world(&data, EventFrequency::Off);
    let storm = advance_month(&mut stormy, &data, &[]);
    let quiet = advance_month(&mut calm, &data, &[]);
    assert!(started(&storm).iter().all(|k| *k == EventKind::Weather));
    assert!(started(&quiet).is_empty());
    let (s, q) = (&storm.airlines[PLAYER.index()], &quiet.airlines[PLAYER.index()]);
    assert!(
        s.flights_cancelled_by_events * 2 > s.flights_scheduled,
        "most legs fall in the storm days: {} of {}",
        s.flights_cancelled_by_events,
        s.flights_scheduled
    );
    assert_eq!(q.flights_cancelled_by_events, 0);
    // Passengers do not blame the airline for the weather.
    assert!(s.service_score >= q.service_score - 1);
    assert!(s.ledger.disruption_cents > q.ledger.disruption_cents);
    // Storms last one month.
    let next = advance_month(&mut stormy, &quiet_data(), &[]);
    assert!(stormy.events.is_empty());
    assert_eq!(next.airlines[PLAYER.index()].flights_cancelled_by_events, 0);
}

#[test]
fn a_pandemic_cuts_demand_and_fades() {
    let mut data = quiet_data();
    data.rules.events.pandemic.chance = 1.0;
    data.rules.events.pandemic.depth = [0.5, 0.5];
    let mut sick = world(&data, EventFrequency::Normal);
    let mut well = world(&data, EventFrequency::Normal);
    let sick_reports = play(&mut sick, &data, 3);
    let well_reports = play(&mut well, &quiet_data(), 3);
    assert_eq!(started(&sick_reports[0]), vec![EventKind::Pandemic]);
    assert!(started(&sick_reports[1]).is_empty(), "one epidemic at a time");
    let passengers = |r: &TurnReport| r.airlines[PLAYER.index()].passengers;
    assert!(passengers(&sick_reports[0]) * 10 < passengers(&well_reports[0]) * 8);
    let cut = sick.events[0].demand_cut_bp;
    let recovery = data.rules.events.pandemic.recovery;
    assert_eq!(
        cut,
        (5000.0 * (1.0 - recovery) * (1.0 - recovery)).round() as u16,
        "faded twice"
    );
}

#[test]
fn a_fuel_shock_lifts_the_fuel_index_and_off_changes_nothing_else() {
    let mut data = quiet_data();
    data.rules.events.fuel_shock_chance = 1.0;
    data.rules.events.fuel_shock_rise = [0.3, 0.3];
    let mut shocked = world(&data, EventFrequency::Normal);
    let mut off = world(&data, EventFrequency::Off);
    let mut baseline = world(&quiet_data(), EventFrequency::Normal);
    advance_month(&mut shocked, &data, &[]);
    let off_report = advance_month(&mut off, &data, &[]);
    let baseline_report = advance_month(&mut baseline, &quiet_data(), &[]);
    let rise = shocked.economy.fuel_index - off.economy.fuel_index;
    assert!((rise - 0.3).abs() < 1e-9, "rise {rise}");
    // The economy draws from its own stream: the business cycle is the same.
    assert_eq!(shocked.economy.business_index, off.economy.business_index);
    // With no event drawn, events on and off give the same month.
    assert_eq!(off_report.airlines, baseline_report.airlines);
    assert_eq!(off.economy, baseline.economy);
}
