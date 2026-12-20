//! Costs, revenue and bookkeeping (turn pipeline stage 9).
//!
//! Every amount is an `i64` in cents. Floating point only appears inside a
//! single cost formula (fuel index, navigation's square root, percentage
//! shares) and is rounded to whole cents immediately. Cost categories follow
//! the gameplay design doc, "Operations facts" (fuel, airport charges,
//! distribution, maintenance, labour, aircraft ownership).

use serde::{Deserialize, Serialize};

use crate::aircraft_type::AircraftType;
use crate::rules::{Rules, ServicePresetRules};

/// Revenue and costs of one period, by category. Unit: cents.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct Ledger {
    /// Ticket sales after refunds.
    pub ticket_revenue_cents: i64,
    /// Bags, seats and onboard sales.
    pub ancillary_revenue_cents: i64,
    /// Jet fuel.
    pub fuel_cents: i64,
    /// Landing fees and passenger charges.
    pub airport_fees_cents: i64,
    /// En-route navigation charges.
    pub navigation_cents: i64,
    /// Ground handling.
    pub handling_cents: i64,
    /// Cockpit and cabin crew.
    pub crew_cents: i64,
    /// Line and base maintenance.
    pub maintenance_cents: i64,
    /// Catering and cabin service.
    pub service_cents: i64,
    /// Sales and distribution.
    pub distribution_cents: i64,
    /// Denied-boarding compensation.
    pub compensation_cents: i64,
    /// Aircraft lease rent.
    pub aircraft_rent_cents: i64,
    /// Depreciation of owned aircraft (not a cash cost).
    pub depreciation_cents: i64,
    /// Fixed overhead: head office, per-aircraft and per-family costs.
    pub overhead_cents: i64,
    /// Route launch marketing.
    pub marketing_cents: i64,
    /// Early lease return penalties.
    pub lease_penalty_cents: i64,
    /// Interest on debt.
    pub interest_cents: i64,
    /// Book value written off when selling aircraft, minus the sale
    /// proceeds (not a cash cost). Absent in reports written before M2.
    #[serde(default)]
    pub aircraft_sale_loss_cents: i64,
}

impl Ledger {
    /// All revenue.
    pub fn revenue(&self) -> i64 {
        self.ticket_revenue_cents + self.ancillary_revenue_cents
    }

    /// All costs, including depreciation and losses on aircraft sales.
    pub fn costs(&self) -> i64 {
        self.cash_costs() + self.depreciation_cents + self.aircraft_sale_loss_cents
    }

    /// Costs paid in cash this period (all costs except depreciation).
    pub fn cash_costs(&self) -> i64 {
        self.fuel_cents
            + self.airport_fees_cents
            + self.navigation_cents
            + self.handling_cents
            + self.crew_cents
            + self.maintenance_cents
            + self.service_cents
            + self.distribution_cents
            + self.compensation_cents
            + self.aircraft_rent_cents
            + self.overhead_cents
            + self.marketing_cents
            + self.lease_penalty_cents
            + self.interest_cents
    }

    /// Revenue minus all costs.
    pub fn profit(&self) -> i64 {
        self.revenue() - self.costs()
    }

    /// Change in cash from operations: revenue minus cash costs.
    pub fn cash_flow(&self) -> i64 {
        self.revenue() - self.cash_costs()
    }

    /// Adds every category of `other` to `self`.
    pub fn add(&mut self, other: &Ledger) {
        self.ticket_revenue_cents += other.ticket_revenue_cents;
        self.ancillary_revenue_cents += other.ancillary_revenue_cents;
        self.fuel_cents += other.fuel_cents;
        self.airport_fees_cents += other.airport_fees_cents;
        self.navigation_cents += other.navigation_cents;
        self.handling_cents += other.handling_cents;
        self.crew_cents += other.crew_cents;
        self.maintenance_cents += other.maintenance_cents;
        self.service_cents += other.service_cents;
        self.distribution_cents += other.distribution_cents;
        self.compensation_cents += other.compensation_cents;
        self.aircraft_rent_cents += other.aircraft_rent_cents;
        self.depreciation_cents += other.depreciation_cents;
        self.overhead_cents += other.overhead_cents;
        self.marketing_cents += other.marketing_cents;
        self.lease_penalty_cents += other.lease_penalty_cents;
        self.interest_cents += other.interest_cents;
        self.aircraft_sale_loss_cents += other.aircraft_sale_loss_cents;
    }
}

/// What one route direction flew and sold in a month.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegActivity<'a> {
    /// Departures.
    pub departures: u32,
    /// Block time of one departure. Unit: minutes.
    pub block_minutes: u32,
    /// Leg distance. Unit: km.
    pub distance_km: u32,
    /// Aircraft type.
    pub aircraft_type: &'a AircraftType,
    /// Installed seats per departure.
    pub seats: u32,
    /// Passengers flown.
    pub boarded: u32,
    /// Passengers denied boarding.
    pub denied: u32,
    /// Ticket revenue after refunds. Unit: cents.
    pub ticket_revenue_cents: i64,
}

/// Rounds a non-negative cost computed in floating point to whole cents.
fn cents(value: f64) -> i64 {
    value.round() as i64
}

/// Variable revenue and costs of one route direction for one month.
///
/// Covers everything that scales with flying and passengers; aircraft
/// ownership, overhead and interest are airline-level costs.
///
/// # Arguments
/// * `leg` - What was flown and sold.
/// * `fuel_index` - Fuel price index of the internal economy.
/// * `preset` - The airline's service preset.
/// * `rules` - Unit costs.
///
/// # Determinism
/// Uses `libm::sqrt`; every category is rounded to whole cents on its own.
pub fn leg_ledger(leg: &LegActivity<'_>, fuel_index: f64, preset: &ServicePresetRules, rules: &Rules) -> Ledger {
    let c = &rules.costs;
    let t = leg.aircraft_type;
    let departures = i64::from(leg.departures);
    let block_minutes_total = departures * i64::from(leg.block_minutes);
    let block_hours = block_minutes_total as f64 / 60.0;
    let boarded = i64::from(leg.boarded);
    // Part of the burn follows the payload: fuller aircraft burn more.
    let seats_flown = departures * i64::from(leg.seats);
    let load_factor = if seats_flown > 0 {
        (boarded as f64 / seats_flown as f64).min(1.0)
    } else {
        0.0
    };
    let load_scale = 1.0 - c.fuel_load_share + c.fuel_load_share * load_factor;
    let fuel_kg = block_hours * f64::from(t.fuel_kg_per_hour) * load_scale;
    let mtow_tonnes = f64::from(t.mtow_kg) / 1000.0;
    let navigation_per_departure =
        f64::from(leg.distance_km) / 100.0 * c.navigation_cents_per_100km as f64 * libm::sqrt(mtow_tonnes / 50.0);
    Ledger {
        ticket_revenue_cents: leg.ticket_revenue_cents,
        ancillary_revenue_cents: boarded * preset.ancillary_cents_per_passenger,
        fuel_cents: cents(fuel_kg * c.fuel_cents_per_kg as f64 * fuel_index),
        airport_fees_cents: cents(departures as f64 * mtow_tonnes * c.landing_cents_per_tonne as f64)
            + boarded * c.passenger_fee_cents,
        navigation_cents: cents(departures as f64 * navigation_per_departure),
        handling_cents: seats_flown * c.handling_cents_per_seat + boarded * c.handling_cents_per_passenger,
        crew_cents: cents(
            block_hours
                * (c.cockpit_cents_per_block_hour + c.cabin_cents_per_block_hour_per_seat * i64::from(leg.seats))
                    as f64,
        ),
        maintenance_cents: cents(block_hours * t.maintenance_cents_per_block_hour as f64),
        service_cents: boarded * preset.service_cents_per_passenger,
        distribution_cents: cents(leg.ticket_revenue_cents.max(0) as f64 * c.distribution_share),
        compensation_cents: i64::from(leg.denied) * rules.booking.denied_boarding_compensation_cents,
        ..Ledger::default()
    }
}

/// Monthly depreciation of an owned aircraft of this type.
///
/// Straight-line from list price to the residual value over the rules'
/// depreciation period.
pub fn monthly_depreciation_cents(aircraft_type: &AircraftType, rules: &Rules) -> i64 {
    let f = &rules.fleet;
    let price = aircraft_type.list_price_cents as f64;
    let depreciable = price * (1.0 - f.residual_share);
    cents(depreciable / f64::from(f.depreciation_years * 12))
}

/// Residual (floor) book value of an owned aircraft of this type.
pub fn residual_value_cents(aircraft_type: &AircraftType, rules: &Rules) -> i64 {
    cents(aircraft_type.list_price_cents as f64 * rules.fleet.residual_share)
}

/// Book value of an owned aircraft of this type at an age: straight-line
/// depreciation from the list price, not below the residual value. Also the
/// price of a used aircraft of that age.
///
/// # Arguments
/// * `age_months` - Age of the airframe. Unit: months.
pub fn book_value_at_age_cents(aircraft_type: &AircraftType, age_months: u32, rules: &Rules) -> i64 {
    let depreciated = monthly_depreciation_cents(aircraft_type, rules) * i64::from(age_months);
    (aircraft_type.list_price_cents - depreciated).max(residual_value_cents(aircraft_type, rules))
}

/// Market dry-lease rent of an aircraft of this type at an age: the new rent
/// less `used_rent_decline_per_year` per year, not below the floor share.
///
/// # Arguments
/// * `age_months` - Age of the airframe. Unit: months.
pub fn lease_rent_at_age_cents(aircraft_type: &AircraftType, age_months: u32, rules: &Rules) -> i64 {
    let f = &rules.fleet;
    let share = (1.0 - f.used_rent_decline_per_year * f64::from(age_months) / 12.0).max(f.used_rent_floor_share);
    cents(aircraft_type.dry_lease_cents_per_month as f64 * share)
}

/// Interest for one month on `debt_cents`.
pub fn monthly_interest_cents(debt_cents: i64, rules: &Rules) -> i64 {
    cents(debt_cents.max(0) as f64 * rules.finance.debt_interest_per_year / 12.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aircraft_type::parse_aircraft_types_csv;

    const RULES_TOML: &str = include_str!("../../../data/rules.toml");
    const TYPES_CSV: &str = include_str!("../../../data/aircraft_types.csv");

    #[test]
    fn profit_is_revenue_minus_costs_and_cash_excludes_depreciation() {
        let ledger = Ledger {
            ticket_revenue_cents: 1000,
            ancillary_revenue_cents: 100,
            fuel_cents: 300,
            depreciation_cents: 50,
            interest_cents: 20,
            ..Ledger::default()
        };
        assert_eq!(ledger.profit(), 1100 - 370);
        assert_eq!(ledger.cash_flow(), 1100 - 320);
    }

    #[test]
    fn a_narrowbody_leg_costs_a_plausible_amount() {
        let rules = Rules::from_toml(RULES_TOML).unwrap();
        let types = parse_aircraft_types_csv(TYPES_CSV).unwrap();
        let n180 = types.iter().find(|t| t.type_code == "N180").unwrap();
        let leg = LegActivity {
            departures: 1,
            block_minutes: 92,
            distance_km: 1000,
            aircraft_type: n180,
            seats: 180,
            boarded: 150,
            denied: 0,
            ticket_revenue_cents: 150 * 16000,
        };
        let ledger = leg_ledger(&leg, 1.0, &rules.service.standard, &rules);
        let per_seat_km = ledger.cash_costs() as f64 / (180.0 * 1000.0);
        // Direct operating cost of 4-15 cents per seat-km before ownership and
        // overhead: above real-world levels, because the game tunes fares and
        // passenger costs up so that profit follows the load factor gently.
        assert!((4.0..15.0).contains(&per_seat_km), "{per_seat_km}");
        assert!(ledger.fuel_cents > 0 && ledger.navigation_cents > 0);
    }
}
