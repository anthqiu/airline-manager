//! Scheduling helpers (turn pipeline stage 5).
//!
//! M1 schedules semi-automatically: each route has a weekly number of round
//! trips and an aircraft type, and all aircraft of that type in the airline's
//! fleet form a pool that flies them. A pool can fly as many round trips as
//! fit into its aircraft's operating days, scaled by the schedule efficiency
//! (positioning and imperfect packing). The per-aircraft weekly timeline of
//! the gameplay design doc arrives with the scheduling UI in M2.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::aircraft_type::AircraftType;
use crate::calendar::departures_in_month;
use crate::game_data::GameData;
use crate::ids::{AircraftTypeId, AirlineId};
use crate::world::{Route, World};

/// Block time of one leg: airborne time at cruise speed plus taxi time.
///
/// # Returns
/// Minutes, rounded to the nearest minute.
pub fn block_minutes(distance_km: u32, aircraft_type: &AircraftType, taxi_minutes: u32) -> u32 {
    let cruise = aircraft_type.cruise_kmh.max(1);
    (distance_km * 60 + cruise / 2) / cruise + taxi_minutes
}

/// Minutes of aircraft time one round trip of `route` uses: two legs and two turnarounds.
pub fn round_trip_minutes(route: &Route, data: &GameData) -> u32 {
    let aircraft_type = data.aircraft_type(route.aircraft_type);
    2 * block_minutes(route.distance_km, aircraft_type, data.rules.ops.taxi_minutes)
        + 2 * aircraft_type.min_turnaround_minutes
}

/// Departures per direction of a route in a month of `days` days.
pub fn route_departures(route: &Route, days: u32) -> u32 {
    departures_in_month(u32::from(route.weekly_round_trips), days)
}

/// Capacity and use of one aircraft-type pool.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct PoolUsage {
    /// Aircraft of the type that can fly this month.
    pub aircraft: u32,
    /// Weekly minutes the pool can fly.
    pub available_minutes_per_week: u32,
    /// Weekly minutes the open routes need.
    pub required_minutes_per_week: u32,
}

impl PoolUsage {
    /// Whether the routes fit into the pool.
    pub fn fits(&self) -> bool {
        self.required_minutes_per_week <= self.available_minutes_per_week
    }
}

/// Weekly minutes `count` aircraft can fly.
pub fn pool_minutes_per_week(count: u32, data: &GameData) -> u32 {
    let ops = &data.rules.ops;
    let raw = f64::from(count) * f64::from(ops.operating_day_minutes) * 7.0 * ops.schedule_efficiency;
    raw.floor() as u32
}

/// Capacity and use of every aircraft-type pool of an airline in the current month.
///
/// Types the airline has aircraft of or routes for appear, in type-ID order.
pub fn pool_usage(world: &World, data: &GameData, airline: AirlineId) -> BTreeMap<AircraftTypeId, PoolUsage> {
    let mut pools: BTreeMap<AircraftTypeId, PoolUsage> = BTreeMap::new();
    for aircraft in world.available_aircraft(airline) {
        pools.entry(aircraft.aircraft_type).or_default().aircraft += 1;
    }
    for route in world.open_routes(airline) {
        pools.entry(route.aircraft_type).or_default().required_minutes_per_week +=
            u32::from(route.weekly_round_trips) * round_trip_minutes(route, data);
    }
    for pool in pools.values_mut() {
        pool.available_minutes_per_week = pool_minutes_per_week(pool.aircraft, data);
    }
    pools
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::AircraftTypeId;

    fn narrowbody() -> AircraftType {
        AircraftType {
            id: AircraftTypeId(0),
            type_code: "N".into(),
            name: "N".into(),
            family: "n".into(),
            seats_max: 190,
            seats_standard: 180,
            range_km: 6000,
            cruise_kmh: 830,
            fuel_kg_per_hour: 2400,
            mtow_kg: 79000,
            min_runway_m: 2000,
            min_turnaround_minutes: 30,
            maintenance_cents_per_block_hour: 90000,
            list_price_cents: 1,
            dry_lease_cents_per_month: 1,
        }
    }

    #[test]
    fn block_time_adds_taxi_to_airborne_time() {
        // 830 km at 830 km/h is 60 minutes airborne.
        assert_eq!(block_minutes(830, &narrowbody(), 20), 80);
        assert_eq!(block_minutes(0, &narrowbody(), 20), 20);
    }
}
