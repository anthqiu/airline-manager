//! Costs, revenue and bookkeeping (turn pipeline stage 9).
//!
//! Every amount is an `i64` in cents. Floating point only appears inside a
//! single cost formula (fuel index, navigation's square root, percentage
//! shares) and is rounded to whole cents immediately. Cost categories follow
//! the gameplay design doc, "Operations facts" (fuel, airport charges,
//! distribution, maintenance, labour, aircraft ownership).

use serde::{Deserialize, Serialize};

use crate::aircraft_type::AircraftType;
use crate::rules::Rules;
use crate::service::ServiceEffect;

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
    /// Depreciation of owned aircraft and airport property (not a cash cost).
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
    /// Cabin refits and retrofits paid this period.
    #[serde(default)]
    pub modification_cents: i64,
    /// C and D checks started this period. Absent in reports written before M3.
    #[serde(default)]
    pub checks_cents: i64,
    /// Delay costs and compensation for cancelled flights. Absent in reports
    /// written before M3.
    #[serde(default)]
    pub disruption_cents: i64,
    /// Pay of the airline's VPs. Absent in reports written before VPs.
    #[serde(default)]
    pub management_cents: i64,
    /// Aircraft storage: monthly parking and the cost of storing and
    /// reactivating. Absent in reports written before storage existed.
    #[serde(default)]
    pub storage_cents: i64,
    /// Hotel rooms and parking/retail concessions. Absent in reports written
    /// before airport property existed.
    #[serde(default)]
    pub property_revenue_cents: i64,
    /// Running airport property: upkeep, lounge visits, hotel operation.
    #[serde(default)]
    pub property_cents: i64,
    /// Stadium naming rights fees and early-termination payments.
    #[serde(default)]
    pub sponsorship_cents: i64,
    /// Book value written off when selling property, minus the proceeds
    /// (not a cash cost).
    #[serde(default)]
    pub property_sale_loss_cents: i64,
}

impl Ledger {
    /// All revenue.
    pub fn revenue(&self) -> i64 {
        self.ticket_revenue_cents + self.ancillary_revenue_cents + self.property_revenue_cents
    }

    /// All costs, including depreciation and losses on aircraft and property sales.
    pub fn costs(&self) -> i64 {
        self.cash_costs() + self.depreciation_cents + self.aircraft_sale_loss_cents + self.property_sale_loss_cents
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
            + self.modification_cents
            + self.checks_cents
            + self.disruption_cents
            + self.management_cents
            + self.storage_cents
            + self.property_cents
            + self.sponsorship_cents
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
        self.modification_cents += other.modification_cents;
        self.checks_cents += other.checks_cents;
        self.disruption_cents += other.disruption_cents;
        self.management_cents += other.management_cents;
        self.storage_cents += other.storage_cents;
        self.property_revenue_cents += other.property_revenue_cents;
        self.property_cents += other.property_cents;
        self.sponsorship_cents += other.sponsorship_cents;
        self.property_sale_loss_cents += other.property_sale_loss_cents;
    }
}

/// What one configuration flew on one route segment in a month.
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
    /// Fuel burn multiplier of the aircraft's retrofits (1.0 for none).
    pub fuel_burn_factor: f64,
    /// Installed seats per departure, per cabin class (first, business,
    /// premium economy, economy).
    pub seats: [u32; 4],
    /// Passengers flown this month, per cabin class.
    pub boarded: [u32; 4],
}

/// Rounds a non-negative cost computed in floating point to whole cents.
fn cents(value: f64) -> i64 {
    value.round() as i64
}

/// Operating costs and ancillary revenue of one configuration on one route
/// segment for one month.
///
/// Covers everything that scales with flying and passengers; ticket sales
/// are booked by market with [`sales_ledger`], and aircraft ownership,
/// overhead and interest are airline-level costs.
///
/// # Arguments
/// * `leg` - What was flown.
/// * `fuel_index` - Fuel price index of the internal economy.
/// * `preset` - The route's service preset.
/// * `rules` - Unit costs and cabin multipliers.
///
/// # Determinism
/// Uses `libm::sqrt`; every category is rounded to whole cents on its own.
pub fn leg_ledger(leg: &LegActivity<'_>, fuel_index: f64, preset: &ServiceEffect, rules: &Rules) -> Ledger {
    let c = &rules.costs;
    let cabin = &rules.cabin;
    let t = leg.aircraft_type;
    let departures = i64::from(leg.departures);
    let block_minutes_total = departures * i64::from(leg.block_minutes);
    let block_hours = block_minutes_total as f64 / 60.0;
    let seats_per_departure: u32 = leg.seats.iter().sum();
    let boarded: i64 = leg.boarded.iter().map(|&b| i64::from(b)).sum();
    // Part of the burn follows the payload: fuller aircraft burn more.
    let seats_flown = departures * i64::from(seats_per_departure);
    let load_factor = if seats_flown > 0 {
        (boarded as f64 / seats_flown as f64).min(1.0)
    } else {
        0.0
    };
    let load_scale = 1.0 - c.fuel_load_share + c.fuel_load_share * load_factor;
    let fuel_kg = block_hours * f64::from(t.fuel_kg_per_hour) * leg.fuel_burn_factor * load_scale;
    let mtow_tonnes = f64::from(t.mtow_kg) / 1000.0;
    let navigation_per_departure =
        f64::from(leg.distance_km) / 100.0 * c.navigation_cents_per_100km as f64 * libm::sqrt(mtow_tonnes / 50.0);
    let weighted = |weights: &[f64; 4], values: &[u32; 4]| -> f64 {
        weights.iter().zip(values).map(|(w, &v)| w * f64::from(v)).sum()
    };
    let crew_seats = weighted(&cabin.crew_seat_weight, &leg.seats);
    Ledger {
        ancillary_revenue_cents: cents(
            weighted(&cabin.ancillary_multiplier, &leg.boarded) * preset.ancillary_cents_per_passenger as f64,
        ),
        fuel_cents: cents(fuel_kg * c.fuel_cents_per_kg as f64 * fuel_index),
        airport_fees_cents: cents(departures as f64 * mtow_tonnes * c.landing_cents_per_tonne as f64)
            + boarded * c.passenger_fee_cents,
        navigation_cents: cents(departures as f64 * navigation_per_departure),
        handling_cents: seats_flown * c.handling_cents_per_seat + boarded * c.handling_cents_per_passenger,
        crew_cents: cents(
            block_hours
                * (c.cockpit_cents_per_block_hour as f64 + c.cabin_cents_per_block_hour_per_seat as f64 * crew_seats),
        ),
        maintenance_cents: cents(block_hours * t.maintenance_cents_per_block_hour as f64),
        service_cents: cents(
            weighted(&cabin.service_cost_multiplier, &leg.boarded) * preset.service_cents_per_passenger as f64,
        ),
        ..Ledger::default()
    }
}

/// Ticket sales of one market for one month: revenue, distribution cost and
/// denied-boarding compensation.
///
/// # Arguments
/// * `ticket_revenue_cents` - Ticket revenue after refunds, all cabins.
/// * `denied` - Passengers denied boarding.
pub fn sales_ledger(ticket_revenue_cents: i64, denied: u32, rules: &Rules) -> Ledger {
    Ledger {
        ticket_revenue_cents,
        distribution_cents: cents(ticket_revenue_cents.max(0) as f64 * rules.costs.distribution_share),
        compensation_cents: i64::from(denied) * rules.booking.denied_boarding_compensation_cents,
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
        let n180 = types.iter().find(|t| t.type_code == "A20N").unwrap();
        let leg = LegActivity {
            departures: 1,
            block_minutes: 92,
            distance_km: 1000,
            aircraft_type: n180,
            fuel_burn_factor: 1.0,
            seats: [0, 0, 0, 180],
            boarded: [0, 0, 0, 150],
        };
        let mut ledger = leg_ledger(
            &leg,
            1.0,
            &rules.service.builtin_effect(crate::ids::ServicePresetId::STANDARD),
            &rules,
        );
        ledger.add(&sales_ledger(150 * 16000, 0, &rules));
        let per_seat_km = ledger.cash_costs() as f64 / (180.0 * 1000.0);
        // Direct operating cost of 4-15 cents per seat-km before ownership and
        // overhead: above real-world levels, because the game tunes fares and
        // passenger costs up so that profit follows the load factor gently.
        assert!((4.0..15.0).contains(&per_seat_km), "{per_seat_km}");
        assert!(ledger.fuel_cents > 0 && ledger.navigation_cents > 0);
    }
}
