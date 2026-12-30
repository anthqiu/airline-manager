//! Numbers the in-game manual and the quick tour quote.
//!
//! The text of the manual lives in the UI's translation files. Every rule
//! figure in it is a placeholder filled from [`ManualFacts`], so the manual
//! stays right when `rules.toml` is tuned.
//!
//! The UI formats each value by the unit its field name ends in: `_bp` as a
//! percentage, `_cents` as money, `_clock_minute` as a time of day,
//! `_delivery_turns` as the month something arrives, such as "next month",
//! other `_turns` as a number of months, `_thousands` as a count multiplied by
//! 1000, and anything else as a plain number.

use serde::Serialize;

use crate::rules::Rules;

/// Rule figures quoted by the manual (see the module documentation for how
/// field names select the format).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ManualFacts {
    /// Most airports on one route.
    pub max_route_airports: u32,
    /// Months a new route takes to reach its full demand.
    pub ramp_up_turns: u32,
    /// Share of its demand a new route gets in its first month.
    pub ramp_up_first_bp: u32,
    /// One-off marketing cost of opening a route.
    pub route_launch_cents: i64,
    /// Shortest distance between two cities with air demand. Unit: km.
    pub min_market_km: u32,
    /// Longest regional route. Unit: km.
    pub regional_max_km: u32,
    /// Longest continental route. Unit: km.
    pub continental_max_km: u32,
    /// How far a fare level can move from the suggested fare, up or down.
    pub fare_adjustment_bp: u32,
    /// Economy saver fare as a share of the base fare.
    pub saver_fare_bp: u32,
    /// Economy discount fare as a share of the base fare.
    pub discount_fare_bp: u32,
    /// Economy flex fare as a share of the base fare.
    pub flex_fare_bp: u32,
    /// Highest overbooking rate.
    pub max_overbooking_bp: u32,
    /// Compensation for each passenger denied boarding.
    pub denied_boarding_cents: i64,
    /// Months from signing the lease of a used aircraft to delivery.
    pub used_lease_delivery_turns: u32,
    /// Months from buying a used aircraft to delivery.
    pub used_delivery_turns: u32,
    /// Months a used aircraft stays on offer.
    pub used_listing_turns: u32,
    /// Months from buying or leasing a new aircraft to delivery.
    pub new_delivery_turns: u32,
    /// Shortest lease. Unit: months.
    pub lease_min_turns: u32,
    /// Penalty for returning a leased aircraft early, as a share of the rent still owed.
    pub early_return_bp: u32,
    /// Deposit paid when buying an aircraft.
    pub deposit_bp: u32,
    /// Discount on book value when selling an aircraft.
    pub resale_discount_bp: u32,
    /// Fixed cost per aircraft per month.
    pub aircraft_overhead_cents: i64,
    /// Fixed cost per aircraft family per month.
    pub family_overhead_cents: i64,
    /// Local time airports open.
    pub airport_open_clock_minute: u32,
    /// Local time airports close.
    pub airport_close_clock_minute: u32,
    /// Largest turnaround buffer. Unit: minutes.
    pub max_buffer_minutes: u32,
    /// Months between C checks.
    pub c_check_interval_turns: u32,
    /// Months a C check takes.
    pub c_check_downtime_turns: u32,
    /// Months between D checks.
    pub d_check_interval_turns: u32,
    /// Months a D check takes.
    pub d_check_downtime_turns: u32,
    /// Months ahead that a check is announced.
    pub check_warning_turns: u32,
    /// One-off cost of putting an aircraft into storage.
    pub storage_entry_cents: i64,
    /// Parking cost of a stored aircraft per month.
    pub storage_monthly_cents: i64,
    /// Cost of bringing a stored aircraft back.
    pub reactivation_cents: i64,
    /// Months until a reactivated aircraft flies.
    pub reactivation_turns: u32,
    /// Latest arrival that still counts as on time. Unit: minutes.
    pub on_time_minutes: u32,
    /// Delay at which a flight is cancelled. Unit: minutes.
    pub cancel_after_minutes: u32,
    /// Cost per passenger of a cancelled flight.
    pub cancellation_cents: i64,
    /// On-time rate below which the service score suffers.
    pub on_time_target_bp: u32,
    /// Average fleet age above which the service score suffers. Unit: years.
    pub age_penalty_from_years: u32,
    /// Months averaged into the brand score.
    pub brand_window_turns: u32,
    /// Airports ranked this high or better need slots.
    pub coordinated_max_rank: u32,
    /// Share of held slots that must be used over a season.
    pub slot_use_bp: u32,
    /// First month of the summer slot season (1-12).
    pub summer_start_month: u32,
    /// First month of the winter slot season (1-12).
    pub winter_start_month: u32,
    /// Hubs an airline can name besides its home base.
    pub max_extra_hubs: u32,
    /// Cost of each named hub per month.
    pub hub_monthly_cents: i64,
    /// Shortest connection at a hub. Unit: minutes.
    pub min_connection_minutes: u32,
    /// Longest connection at a hub. Unit: minutes.
    pub max_connection_minutes: u32,
    /// Most departures the planner gives an airline per slot at the busiest airports.
    pub departures_per_slot: u32,
    /// Length of those slots. Unit: minutes.
    pub departure_slot_minutes: u32,
    /// Months the economy forecast looks ahead.
    pub forecast_turns: u32,
    /// Interest on debt per year.
    pub interest_bp: u32,
    /// Credit every airline has without owning aircraft.
    pub base_credit_cents: i64,
    /// Extra credit per unit of owned aircraft book value.
    pub loan_to_value_bp: u32,
    /// Months in a row with negative cash that end the game.
    pub bankruptcy_turns: u32,
    /// Months a bankrupt rival stays for sale.
    pub sale_listing_turns: u32,
    /// Months to build a lounge.
    pub lounge_build_turns: u32,
    /// Months to build a parking and retail concession.
    pub retail_build_turns: u32,
    /// Months to build a hotel.
    pub hotel_build_turns: u32,
    /// Length of a stadium naming contract. Unit: months.
    pub naming_term_turns: u32,
    /// Smallest city with a stadium for sale. Unit: thousands of people.
    pub stadium_min_population_thousands: u32,
}

/// A fraction in basis points, rounded.
fn to_bp(fraction: f64) -> u32 {
    libm::round(fraction * 10_000.0).max(0.0) as u32
}

/// Collects the figures the manual quotes from the rules.
pub fn manual_facts(rules: &Rules) -> ManualFacts {
    let (fleet, checks, ops) = (&rules.fleet, &rules.maintenance, &rules.operations);
    let ramp_up = &rules.demand.ramp_up;
    ManualFacts {
        max_route_airports: rules.network.max_route_airports as u32,
        ramp_up_turns: ramp_up.len() as u32,
        ramp_up_first_bp: to_bp(ramp_up.first().copied().unwrap_or(1.0)),
        route_launch_cents: rules.costs.route_launch_cents,
        min_market_km: libm::round(rules.demand.min_distance_km) as u32,
        regional_max_km: rules.service.route_class.regional_max_km,
        continental_max_km: rules.service.route_class.continental_max_km,
        fare_adjustment_bp: to_bp(rules.fares.max_adjustment),
        saver_fare_bp: to_bp(rules.fares.ladder[0]),
        discount_fare_bp: to_bp(rules.fares.ladder[1]),
        flex_fare_bp: to_bp(rules.fares.ladder[3]),
        max_overbooking_bp: u32::from(rules.booking.max_overbooking_bp),
        denied_boarding_cents: rules.booking.denied_boarding_compensation_cents,
        used_lease_delivery_turns: fleet.used_lease_delivery_turns,
        used_delivery_turns: fleet.used_delivery_turns,
        used_listing_turns: rules.used_market.listing_turns,
        new_delivery_turns: fleet.new_delivery_turns,
        lease_min_turns: fleet.dry_lease_min_term_turns,
        early_return_bp: to_bp(fleet.early_return_penalty_share),
        deposit_bp: to_bp(fleet.purchase_deposit_share),
        resale_discount_bp: to_bp(fleet.resale_discount),
        aircraft_overhead_cents: rules.costs.overhead_cents_per_aircraft,
        family_overhead_cents: rules.costs.overhead_cents_per_family,
        airport_open_clock_minute: rules.ops.airport_open_minute,
        airport_close_clock_minute: rules.ops.airport_close_minute,
        max_buffer_minutes: u32::from(ops.max_turnaround_buffer_minutes),
        c_check_interval_turns: checks.c_check_interval_turns,
        c_check_downtime_turns: checks.c_check_downtime_turns,
        d_check_interval_turns: checks.d_check_interval_turns,
        d_check_downtime_turns: checks.d_check_downtime_turns,
        check_warning_turns: checks.warning_turns,
        storage_entry_cents: fleet.storage_entry_cents,
        storage_monthly_cents: fleet.storage_monthly_cents,
        reactivation_cents: fleet.reactivation_cents,
        reactivation_turns: fleet.reactivation_turns,
        on_time_minutes: ops.on_time_minutes,
        cancel_after_minutes: ops.cancel_after_minutes,
        cancellation_cents: ops.cancellation_cents_per_passenger,
        on_time_target_bp: to_bp(rules.service_score.on_time_target_percent / 100.0),
        age_penalty_from_years: rules.service_score.age_penalty_from_years,
        brand_window_turns: rules.service_score.brand_window_months as u32,
        coordinated_max_rank: rules.slots.coordinated_max_rank,
        slot_use_bp: to_bp(rules.slots.use_threshold),
        summer_start_month: u32::from(rules.slots.season_start_months[0]),
        winter_start_month: u32::from(rules.slots.season_start_months[1]),
        max_extra_hubs: u32::from(rules.hubs.max_extra_hubs),
        hub_monthly_cents: rules.hubs.monthly_cost_cents,
        min_connection_minutes: u32::from(rules.hubs.min_connection_minutes),
        max_connection_minutes: u32::from(rules.hubs.max_connection_minutes),
        departures_per_slot: u32::from(rules.ops.departures_per_slot[0]),
        departure_slot_minutes: u32::from(rules.ops.departure_slot_minutes),
        forecast_turns: rules.economy.forecast_months,
        interest_bp: to_bp(rules.finance.debt_interest_per_year),
        base_credit_cents: rules.finance.base_credit_cents,
        loan_to_value_bp: to_bp(rules.finance.loan_to_value),
        bankruptcy_turns: u32::from(rules.finance.bankruptcy_after_negative_turns),
        sale_listing_turns: rules.finance.sale_listing_turns,
        lounge_build_turns: rules.property.lounge.build_turns,
        retail_build_turns: rules.property.retail.build_turns,
        hotel_build_turns: rules.property.hotel.build_turns,
        naming_term_turns: rules.property.naming.term_turns,
        stadium_min_population_thousands: rules.property.naming.min_population_thousands,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_follow_the_rules() {
        let text = include_str!("../../../data/rules.toml");
        let mut rules = Rules::from_toml(text).expect("base rules parse");
        rules.fleet.dry_lease_min_term_turns = 7;
        rules.slots.use_threshold = 0.55;
        let facts = manual_facts(&rules);
        assert_eq!(facts.lease_min_turns, 7);
        assert_eq!(facts.slot_use_bp, 5500);
        assert_eq!(facts.fare_adjustment_bp, to_bp(rules.fares.max_adjustment));
    }
}
