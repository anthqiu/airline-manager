//! Unit economics of a fleet at a given load factor, for balance checks.
//!
//! Not part of the turn pipeline. It answers "what margin does this fleet
//! make if every aircraft flies as much as the curfew allows at this load
//! factor?" using the same cost code as the turn ([`leg_ledger`] and the
//! airline-level overhead, rent and depreciation). The balance targets in
//! the gameplay design are checked against it in tests, and `sim-cli
//! economics` prints it for tuning.

use crate::aircraft_type::AircraftType;
pub use crate::cabin::typical_stage_km;
use crate::cabin::{CabinClass, CabinLayout, reference_layout, seats};
use crate::finance::{
    Ledger, LegActivity, book_value_at_age_cents, lease_rent_at_age_cents, leg_ledger, monthly_depreciation_cents,
    residual_value_cents, sales_ledger,
};
use crate::game_data::GameData;
use crate::ids::ServicePresetId;
use crate::maintenance::{CheckKind, check_cost_cents};
use crate::rules::Rules;
use crate::scenario::{Scenario, ScenarioError, ScenarioOwnership};
use crate::schedule::{block_minutes, weekly_round_trip_capacity};
use crate::world::RouteClass;

/// Average ticket price as a share of the suggested base fare, as measured
/// on the M1 scenario: the fare ladder sells most seats below the base fare.
/// A calibration constant for balance checks, not a game rule.
pub const TYPICAL_YIELD_SHARE: f64 = 0.85;

/// How a fleet entry is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holding {
    /// Dry-leased at the market rent for its age.
    Leased,
    /// Owned; depreciates from its book value at its age.
    Owned,
}

/// Some aircraft of one type flying one typical stage length.
#[derive(Debug, Clone, Copy)]
pub struct FleetEntry<'a> {
    /// The type.
    pub aircraft_type: &'a AircraftType,
    /// Cabin layout of each aircraft.
    pub cabin: CabinLayout,
    /// Number of aircraft.
    pub count: u32,
    /// Age of each aircraft. Unit: months.
    pub age_months: u32,
    /// Lease or own.
    pub holding: Holding,
    /// Distance of the routes they fly. Unit: km.
    pub stage_km: u32,
    /// Service preset of those routes.
    pub preset: ServicePresetId,
}

/// A scenario's starting fleet, each type in its reference layout
/// ([`reference_layout`]) flying its typical stage length with the
/// airline's default service for that route class.
///
/// # Errors
/// [`ScenarioError::UnknownAircraftType`] for a type code not in the data.
pub fn scenario_fleet<'a>(
    scenario: &Scenario,
    data: &'a GameData,
    holding: Option<Holding>,
) -> Result<Vec<FleetEntry<'a>>, ScenarioError> {
    scenario
        .fleet
        .iter()
        .map(|entry| {
            let id = data
                .aircraft_type_id(&entry.aircraft_type)
                .ok_or_else(|| ScenarioError::UnknownAircraftType(entry.aircraft_type.clone()))?;
            let aircraft_type = data.aircraft_type(id);
            let stage_km = typical_stage_km(aircraft_type);
            let cabin = reference_layout(aircraft_type, &data.rules);
            Ok(FleetEntry {
                aircraft_type,
                cabin,
                count: entry.count,
                age_months: entry.age_months,
                holding: holding.unwrap_or(match entry.ownership {
                    ScenarioOwnership::Owned => Holding::Owned,
                    ScenarioOwnership::DryLease => Holding::Leased,
                }),
                stage_km,
                preset: scenario
                    .airline
                    .service_defaults
                    .preset(RouteClass::of(stage_km, &data.rules.service.route_class)),
            })
        })
        .collect()
}

/// Round trips per week one aircraft flies on a route of this length, as
/// the market query estimates it ([`weekly_round_trip_capacity`]).
pub fn round_trips_per_week(aircraft_type: &AircraftType, stage_km: u32, rules: &Rules) -> u32 {
    let block = block_minutes(stage_km, aircraft_type, rules.ops.taxi_minutes);
    weekly_round_trip_capacity(&[block, block], aircraft_type.min_turnaround_minutes, &rules.ops)
}

/// One month of a fleet flying at a fixed load factor and average fare.
///
/// # Arguments
/// * `fleet` - The aircraft and what they fly.
/// * `load_factor` - Passengers per seat, 0..=1.
/// * `yield_share` - Average ticket price as a share of the suggested base
///   fare for the distance (the fare ladder and buckets sold bring it below 1).
/// * `rules` - Unit costs.
///
/// # Returns
/// The airline's ledger for a 30.4-day month, including overhead for the
/// whole fleet, rent or depreciation, C and D checks spread over their
/// intervals, and no interest, marketing or delay costs. Aircraft fly the
/// share of months they are not in the hangar for a check.
pub fn fleet_month(fleet: &[FleetEntry<'_>], load_factor: f64, yield_share: f64, rules: &Rules) -> Ledger {
    let weeks_per_month = 365.0 / 12.0 / 7.0;
    let m = &rules.maintenance;
    let availability = 1.0
        - f64::from(m.c_check_downtime_turns) / f64::from(m.c_check_interval_turns)
        - f64::from(m.d_check_downtime_turns) / f64::from(m.d_check_interval_turns);
    let mut ledger = Ledger::default();
    let mut families: Vec<&str> = Vec::new();
    for entry in fleet {
        let t = entry.aircraft_type;
        let trips = f64::from(round_trips_per_week(t, entry.stage_km, rules)) * weeks_per_month * availability;
        let departures = (trips * 2.0).round() as u32 * entry.count;
        let seats = seats(t, &entry.cabin);
        let boarded = seats.map(|s| (f64::from(departures) * f64::from(s) * load_factor).round() as u32);
        let route_class = RouteClass::of(entry.stage_km, &rules.service.route_class);
        let premium = rules.cabin.fare_multipliers(route_class);
        let fare = rules.reference_fare_cents(f64::from(entry.stage_km)) as f64 * yield_share;
        let ticket_revenue: f64 = CabinClass::ALL
            .iter()
            .map(|&class| {
                let multiplier = premium.get(class.index()).copied().unwrap_or(1.0);
                f64::from(boarded[class.index()]) * fare * multiplier
            })
            .sum();
        ledger.add(&sales_ledger(ticket_revenue.round() as i64, 0, rules));
        ledger.add(&leg_ledger(
            &LegActivity {
                departures,
                block_minutes: block_minutes(entry.stage_km, t, rules.ops.taxi_minutes),
                distance_km: entry.stage_km,
                aircraft_type: t,
                fuel_burn_factor: 1.0,
                seats,
                boarded,
            },
            1.0,
            &rules.service.builtin_effect(entry.preset),
            rules,
        ));
        let count = i64::from(entry.count);
        ledger.overhead_cents += rules.costs.overhead_cents_per_aircraft * count;
        let checks = check_cost_cents(t, CheckKind::C, m) as f64 / f64::from(m.c_check_interval_turns)
            + check_cost_cents(t, CheckKind::D, m) as f64 / f64::from(m.d_check_interval_turns);
        ledger.checks_cents += checks.round() as i64 * count;
        match entry.holding {
            Holding::Leased => {
                ledger.aircraft_rent_cents += lease_rent_at_age_cents(t, entry.age_months, rules) * count
            }
            Holding::Owned => {
                let headroom = book_value_at_age_cents(t, entry.age_months, rules) - residual_value_cents(t, rules);
                ledger.depreciation_cents += monthly_depreciation_cents(t, rules).min(headroom.max(0)) * count;
            }
        }
        if !families.contains(&t.family.as_str()) {
            families.push(t.family.as_str());
        }
    }
    ledger.overhead_cents +=
        rules.costs.overhead_cents_per_month + rules.costs.overhead_cents_per_family * families.len() as i64;
    ledger
}

/// Profit as a share of revenue; 0 when there is no revenue.
pub fn margin(ledger: &Ledger) -> f64 {
    let revenue = ledger.revenue();
    if revenue == 0 {
        0.0
    } else {
        ledger.profit() as f64 / revenue as f64
    }
}
