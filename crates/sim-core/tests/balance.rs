//! Balance targets of the base data, checked with [`sim_core::economics`].
//!
//! The maintainer's target for the sandbox start (leased fleet, aircraft
//! flying as much as the curfew allows, typical fares): about a 10% margin
//! at a 70% load factor and about 20% when full. Buying the same fleet must
//! not be clearly more profitable than leasing it.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use sim_core::economics::{Holding, TYPICAL_YIELD_SHARE, fleet_month, margin, scenario_fleet};
use sim_core::game_data::{DataSources, GameData};
use sim_core::scenario::Scenario;

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const SANDBOX_TOML: &str = include_str!("../../../data/scenarios/sandbox_start.toml");

fn data() -> &'static GameData {
    static DATA: OnceLock<GameData> = OnceLock::new();
    DATA.get_or_init(|| GameData::load(&SOURCES).unwrap())
}

fn start_margin(holding: Holding, load_factor: f64) -> f64 {
    let data = data();
    let scenario = Scenario::from_toml("sandbox_start.toml", SANDBOX_TOML).unwrap();
    let fleet = scenario_fleet(&scenario, data, Some(holding)).unwrap();
    margin(&fleet_month(&fleet, load_factor, TYPICAL_YIELD_SHARE, &data.rules))
}

#[test]
fn leased_start_fleet_makes_about_ten_percent_at_seventy_percent_load() {
    let m = start_margin(Holding::Leased, 0.7);
    assert!((0.08..=0.12).contains(&m), "margin {m}");
}

#[test]
fn leased_start_fleet_makes_about_twenty_percent_when_full() {
    let m = start_margin(Holding::Leased, 1.0);
    assert!((0.18..=0.22).contains(&m), "margin {m}");
}

#[test]
fn owning_the_start_fleet_is_not_clearly_better_than_leasing() {
    for load_factor in [0.7, 1.0] {
        let owned = start_margin(Holding::Owned, load_factor);
        let leased = start_margin(Holding::Leased, load_factor);
        assert!(
            owned <= leased + 0.02,
            "owned {owned} vs leased {leased} at {load_factor}"
        );
    }
}

const US_EAST_TOML: &str = include_str!("../../../data/scenarios/us_east_hubs.toml");

/// Every type of the reference network, leased and flying its typical
/// stage, stays near the start fleet's margins: no type, wide-body
/// long-haul included, makes much more than the leased start.
#[test]
fn no_fleet_type_clearly_out_earns_the_start_fleet() {
    let data = data();
    let scenario = Scenario::from_toml("us_east_hubs.toml", US_EAST_TOML).unwrap();
    for entry in scenario_fleet(&scenario, data, Some(Holding::Leased)).unwrap() {
        let at = |load_factor| margin(&fleet_month(&[entry], load_factor, TYPICAL_YIELD_SHARE, &data.rules));
        let (partly, full) = (at(0.7), at(1.0));
        let code = &entry.aircraft_type.type_code;
        assert!((-0.05..=0.16).contains(&partly), "{code} at 70%: {partly}");
        assert!((0.10..=0.25).contains(&full), "{code} full: {full}");
    }
}
