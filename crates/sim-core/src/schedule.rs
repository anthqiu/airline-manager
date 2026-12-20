//! Aircraft scheduling (turn pipeline stage 5).
//!
//! Every aircraft has a weekly rotation: a list of legs with departure times
//! that repeats every week of the month (gameplay design doc, "Route and
//! aircraft scheduling"). A rotation is either:
//!
//! * **manual**: set by the player with [`Command::SetRotation`] and checked
//!   by [`check_rotation`] against the hard constraints, or
//! * **automatic** (semi-automatic in the design doc): the player only sets
//!   each route's weekly round trips and aircraft type, and [`plan_airline`]
//!   builds the rotations of the airline's automatic aircraft every month.
//!
//! Hard constraints, for both kinds:
//!
//! * block time = distance / cruise speed + taxi time ([`block_minutes`]);
//! * consecutive legs connect: each leg departs from where the previous one
//!   arrived, and the rotation ends where it starts so it can repeat weekly;
//! * at least the type's minimum turnaround between legs;
//! * no departure or arrival during the night curfew (`[ops]` in
//!   `rules.toml`), in the airport's local time;
//! * the route's aircraft type flies it, which also enforces range.
//!
//! Times are minutes from Monday 00:00 UTC. Local time is approximated by the
//! airport's solar offset, `round(longitude / 15)` hours ([`utc_offset_minutes`]),
//! until airports carry real time zones. Slots arrive in a later milestone.
//!
//! [`Command::SetRotation`]: crate::command::Command::SetRotation

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::aircraft_type::AircraftType;
use crate::airport::Airport;
use crate::game_data::GameData;
use crate::ids::{AircraftId, AircraftTypeId, AirlineId, AirportId, RouteId};
use crate::rules::OpsRules;
use crate::world::{Aircraft, Route, World};

/// Minutes in a week; rotations repeat with this period.
pub const MINUTES_PER_WEEK: i32 = 7 * MINUTES_PER_DAY;

/// Minutes in a day.
pub const MINUTES_PER_DAY: i32 = 1440;

/// Which way a leg flies along its route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// From the route's origin to its destination.
    Out,
    /// From the route's destination back to its origin.
    Back,
}

/// One leg of an aircraft's weekly rotation.
///
/// Legs order by departure time first (field order matters for the derived
/// `Ord`), so sorting a rotation puts it in flying order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RotationLeg {
    /// Departure time. Unit: minutes from Monday 00:00 UTC, `0..10080`.
    pub departure_minute: u16,
    /// The route flown.
    pub route: RouteId,
    /// Which way.
    pub direction: Direction,
}

/// Who plans an aircraft's rotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum RotationMode {
    /// [`plan_airline`] rebuilds the rotation every month.
    #[default]
    Auto,
    /// The player set the rotation; it stays until changed.
    Manual,
}

/// Why a manual rotation breaks the hard constraints.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RotationError {
    /// A departure time outside `0..10080`.
    #[error("leg {leg}: departure must be within the week (0..10080 minutes)")]
    DepartureOutOfWeek {
        /// Index of the leg in departure order.
        leg: usize,
    },
    /// The route does not exist, is closed or belongs to another airline.
    #[error("leg {leg}: route {route:?} is not an open route of this airline")]
    NotOwnRoute {
        /// Index of the leg in departure order.
        leg: usize,
        /// The route.
        route: RouteId,
    },
    /// The route is assigned to another aircraft type.
    #[error("leg {leg}: route {route:?} is flown by another aircraft type")]
    WrongAircraftType {
        /// Index of the leg in departure order.
        leg: usize,
        /// The route.
        route: RouteId,
    },
    /// A departure or arrival falls in an airport's night curfew.
    #[error("leg {leg}: {airport:?} is closed at that time")]
    Curfew {
        /// Index of the leg in departure order.
        leg: usize,
        /// The closed airport.
        airport: AirportId,
    },
    /// A leg does not depart from where the previous leg arrived.
    #[error("leg {leg} does not depart from where the previous leg arrived")]
    NotConnected {
        /// Index of the leg in departure order (0 is checked against the last leg).
        leg: usize,
    },
    /// Less than the minimum turnaround before a leg, or legs overlap.
    #[error("leg {leg} departs before the aircraft is turned around")]
    TurnaroundTooShort {
        /// Index of the leg in departure order (0 is checked against the last leg).
        leg: usize,
    },
}

/// Block time of one leg: airborne time at cruise speed plus taxi time.
///
/// # Returns
/// Minutes, rounded to the nearest minute.
pub fn block_minutes(distance_km: u32, aircraft_type: &AircraftType, taxi_minutes: u32) -> u32 {
    let cruise = aircraft_type.cruise_kmh.max(1);
    (distance_km * 60 + cruise / 2) / cruise + taxi_minutes
}

/// Block time of one leg of `route` with the route's aircraft type. Unit: minutes.
pub fn route_block_minutes(route: &Route, data: &GameData) -> u32 {
    block_minutes(
        route.distance_km,
        data.aircraft_type(route.aircraft_type),
        data.rules.ops.taxi_minutes,
    )
}

/// The airports a leg flies from and to.
pub fn leg_airports(route: &Route, direction: Direction) -> (AirportId, AirportId) {
    match direction {
        Direction::Out => (route.origin, route.destination),
        Direction::Back => (route.destination, route.origin),
    }
}

/// Approximate offset of an airport's local time from UTC: its solar time
/// rounded to whole hours. Unit: minutes.
///
/// # Determinism
/// Uses `libm::round`.
pub fn utc_offset_minutes(airport: &Airport) -> i32 {
    (libm::round(airport.position.lon_deg / 15.0) as i32) * 60
}

/// Whether an airport is open at a moment, by its local time of day.
fn is_open(utc_minute: i32, offset: i32, ops: &OpsRules) -> bool {
    let local = (utc_minute + offset).rem_euclid(MINUTES_PER_DAY);
    let (open, close) = (ops.airport_open_minute as i32, ops.airport_close_minute as i32);
    open <= local && local <= close
}

/// The first moment at or after `utc_minute` when the airport is open.
fn next_open(utc_minute: i32, offset: i32, ops: &OpsRules) -> i32 {
    let local = (utc_minute + offset).rem_euclid(MINUTES_PER_DAY);
    let (open, close) = (ops.airport_open_minute as i32, ops.airport_close_minute as i32);
    if local < open {
        utc_minute + (open - local)
    } else if local > close {
        utc_minute + (MINUTES_PER_DAY - local + open)
    } else {
        utc_minute
    }
}

/// Checks a manual rotation against the hard constraints.
///
/// # Arguments
/// * `aircraft` - The aircraft that would fly it.
/// * `legs` - The legs in any order; they are checked in departure order.
///
/// # Returns
/// The legs sorted by departure time.
///
/// # Errors
/// The first [`RotationError`] in departure order.
pub fn check_rotation(
    world: &World,
    data: &GameData,
    aircraft: &Aircraft,
    legs: &[RotationLeg],
) -> Result<Vec<RotationLeg>, RotationError> {
    let ops = &data.rules.ops;
    let mut sorted = legs.to_vec();
    sorted.sort();
    let turnaround = data.aircraft_type(aircraft.aircraft_type).min_turnaround_minutes as i32;
    // (from, to, departure, arrival) per leg.
    let mut timed = Vec::with_capacity(sorted.len());
    for (leg, l) in sorted.iter().enumerate() {
        if i32::from(l.departure_minute) >= MINUTES_PER_WEEK {
            return Err(RotationError::DepartureOutOfWeek { leg });
        }
        let route = world
            .route(l.route)
            .filter(|r| r.is_open && r.airline == aircraft.airline)
            .ok_or(RotationError::NotOwnRoute { leg, route: l.route })?;
        if route.aircraft_type != aircraft.aircraft_type {
            return Err(RotationError::WrongAircraftType { leg, route: l.route });
        }
        let (from, to) = leg_airports(route, l.direction);
        let departure = i32::from(l.departure_minute);
        let arrival = departure + route_block_minutes(route, data) as i32;
        for (airport, moment) in [(from, departure), (to, arrival)] {
            if !is_open(moment, utc_offset_minutes(data.airport(airport)), ops) {
                return Err(RotationError::Curfew { leg, airport });
            }
        }
        timed.push((from, to, departure, arrival));
    }
    for leg in 0..timed.len() {
        let previous = if leg == 0 { timed.len() - 1 } else { leg - 1 };
        let (from, _, departure, _) = timed[leg];
        let (_, previous_to, _, previous_arrival) = timed[previous];
        if from != previous_to {
            return Err(RotationError::NotConnected { leg });
        }
        // The first leg follows the last leg of the previous week.
        let departure = if leg == 0 {
            departure + MINUTES_PER_WEEK
        } else {
            departure
        };
        if departure < previous_arrival + turnaround {
            return Err(RotationError::TurnaroundTooShort { leg });
        }
    }
    Ok(sorted)
}

/// Weekly departures per route direction of one aircraft's rotation.
pub fn rotation_counts(rotation: &[RotationLeg]) -> BTreeMap<(RouteId, Direction), u32> {
    let mut counts = BTreeMap::new();
    for leg in rotation {
        *counts.entry((leg.route, leg.direction)).or_default() += 1;
    }
    counts
}

/// The result of planning an airline's automatic aircraft for one month.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AirlinePlan {
    /// New rotation of every automatic aircraft that can fly this month, by ID.
    pub rotations: BTreeMap<AircraftId, Vec<RotationLeg>>,
    /// Round trips per week that no aircraft could fly, by route.
    pub unscheduled: BTreeMap<RouteId, u32>,
}

/// An automatic aircraft while its week is being filled.
struct Planned {
    id: AircraftId,
    /// Airport where the aircraft starts and ends every round trip.
    station: Option<AirportId>,
    /// When it is next free to depart. Unit: minutes from Monday 00:00 UTC.
    free_at: i32,
    /// First departure of the week, which the week's last turnaround must not pass.
    first_departure: Option<i32>,
    legs: Vec<RotationLeg>,
}

/// One round trip the planner has to place.
struct Task {
    day: i32,
    route: RouteId,
    duration: i32,
}

/// Departure of the outbound leg, departure of the return leg and arrival
/// back at the origin of the earliest round trip that starts at or after
/// `earliest`, or `None` if it cannot start by `latest_departure`.
fn earliest_round_trip(
    earliest: i32,
    latest_departure: i32,
    block: i32,
    turnaround: i32,
    offsets: (i32, i32),
    ops: &OpsRules,
) -> Option<(i32, i32, i32)> {
    let (origin, destination) = offsets;
    let mut out = earliest;
    // Each pass moves `out` forward to satisfy one curfew; a few passes settle it.
    for _ in 0..8 {
        out = next_open(out, origin, ops);
        if out > latest_departure {
            return None;
        }
        let arrival = out + block;
        if !is_open(arrival, destination, ops) {
            out = next_open(arrival, destination, ops) - block;
            continue;
        }
        let mut back = next_open(arrival + turnaround, destination, ops);
        for _ in 0..8 {
            if is_open(back + block, origin, ops) {
                return Some((out, back, back + block));
            }
            back = next_open(next_open(back + block, origin, ops) - block, destination, ops);
        }
        return None;
    }
    None
}

/// Round trips one aircraft can fly per week on a route, as the planner
/// would place them back to back from one station.
///
/// Both ends are assumed to share a time zone, so this is an estimate for
/// routes that cross zones. Unlike a "fits in one day" rule it counts
/// long-haul round trips that span several days.
///
/// # Arguments
/// * `block` - Block minutes of one leg.
/// * `turnaround` - Minimum turnaround of the type, in minutes.
/// * `ops` - Curfew hours.
///
/// # Determinism
/// Integer arithmetic only.
pub fn weekly_round_trip_capacity(block: u32, turnaround: u32, ops: &OpsRules) -> u32 {
    let (block, turnaround) = (block as i32, turnaround as i32);
    let mut free_at = i32::MIN;
    let mut first: Option<i32> = None;
    let mut count = 0;
    for day in 0..7 {
        let day_start = day * MINUTES_PER_DAY;
        let latest_departure = day_start + ops.airport_close_minute as i32;
        while let Some(times) =
            earliest_round_trip(free_at.max(day_start), latest_departure, block, turnaround, (0, 0), ops)
        {
            if times.2 + turnaround > first.unwrap_or(times.0) + MINUTES_PER_WEEK {
                return count;
            }
            first.get_or_insert(times.0);
            free_at = times.2 + turnaround;
            count += 1;
        }
    }
    count
}

/// Plans the weekly rotations of an airline's automatic aircraft.
///
/// For each aircraft type, every open route of that type needs its weekly
/// round trips minus the ones manual rotations already fly. They are spread
/// evenly over the days of the week and placed one by one, longest first
/// within a day, on the aircraft that can depart earliest. Every aircraft
/// stays at one station, flying out-and-back round trips from it. Round trips
/// that fit no aircraft are reported as unscheduled.
///
/// Only aircraft that can fly in the current month take part.
///
/// # Determinism
/// Integer arithmetic only; routes, days and aircraft are visited in ID order.
pub fn plan_airline(world: &World, data: &GameData, airline: AirlineId) -> AirlinePlan {
    let ops = &data.rules.ops;
    let mut manual: BTreeMap<(RouteId, Direction), u32> = BTreeMap::new();
    let mut auto_by_type: BTreeMap<AircraftTypeId, Vec<Planned>> = BTreeMap::new();
    for aircraft in world.available_aircraft(airline) {
        match aircraft.rotation_mode {
            RotationMode::Manual => {
                for (key, count) in rotation_counts(&aircraft.rotation) {
                    *manual.entry(key).or_default() += count;
                }
            }
            RotationMode::Auto => auto_by_type.entry(aircraft.aircraft_type).or_default().push(Planned {
                id: aircraft.id,
                station: None,
                free_at: i32::MIN,
                first_departure: None,
                legs: Vec::new(),
            }),
        }
    }

    let mut plan = AirlinePlan::default();
    let mut tasks_by_type: BTreeMap<AircraftTypeId, Vec<Task>> = BTreeMap::new();
    for route in world.open_routes(airline) {
        let flown = |d| manual.get(&(route.id, d)).copied().unwrap_or(0);
        let remaining =
            u32::from(route.weekly_round_trips).saturating_sub(flown(Direction::Out).min(flown(Direction::Back)));
        let aircraft_type = data.aircraft_type(route.aircraft_type);
        let duration = 2 * (route_block_minutes(route, data) + aircraft_type.min_turnaround_minutes) as i32;
        let tasks = tasks_by_type.entry(route.aircraft_type).or_default();
        for k in 0..remaining {
            tasks.push(Task {
                day: (k * 7 / remaining) as i32,
                route: route.id,
                duration,
            });
        }
    }

    for (aircraft_type, mut tasks) in tasks_by_type {
        tasks.sort_by(|a, b| {
            a.day
                .cmp(&b.day)
                .then(b.duration.cmp(&a.duration))
                .then(a.route.cmp(&b.route))
        });
        let mut fleet = auto_by_type.remove(&aircraft_type).unwrap_or_default();
        let turnaround = data.aircraft_type(aircraft_type).min_turnaround_minutes as i32;
        for task in &tasks {
            let route = &world.routes[task.route.index()];
            let block = route_block_minutes(route, data) as i32;
            let offsets = (
                utc_offset_minutes(data.airport(route.origin)),
                utc_offset_minutes(data.airport(route.destination)),
            );
            // The task's day, in the origin's local time.
            let day_start = task.day * MINUTES_PER_DAY - offsets.0;
            let latest_departure = day_start + ops.airport_close_minute as i32;
            let mut best: Option<(i32, usize, (i32, i32, i32))> = None;
            for (index, planned) in fleet.iter().enumerate() {
                if planned.station.is_some_and(|s| s != route.origin) {
                    continue;
                }
                let earliest = planned.free_at.max(day_start);
                let Some(times) = earliest_round_trip(earliest, latest_departure, block, turnaround, offsets, ops)
                else {
                    continue;
                };
                let first = planned.first_departure.unwrap_or(times.0);
                if times.2 + turnaround > first + MINUTES_PER_WEEK {
                    continue;
                }
                // Earliest departure wins; on a tie, an aircraft already
                // based at the station, then the lowest ID.
                let rank = (times.0, planned.station.is_none() as usize);
                if best.is_none_or(|(t, i, _)| rank < (t, fleet[i].station.is_none() as usize)) {
                    best = Some((times.0, index, times));
                }
            }
            match best {
                Some((_, index, (out, back, arrival))) => {
                    let planned = &mut fleet[index];
                    planned.station = Some(route.origin);
                    planned.first_departure.get_or_insert(out);
                    planned.free_at = arrival + turnaround;
                    for (direction, departure) in [(Direction::Out, out), (Direction::Back, back)] {
                        planned.legs.push(RotationLeg {
                            route: route.id,
                            direction,
                            departure_minute: departure.rem_euclid(MINUTES_PER_WEEK) as u16,
                        });
                    }
                }
                None => *plan.unscheduled.entry(task.route).or_default() += 1,
            }
        }
        for mut planned in fleet {
            planned.legs.sort();
            plan.rotations.insert(planned.id, planned.legs);
        }
    }
    for fleet in auto_by_type.into_values() {
        for planned in fleet {
            plan.rotations.insert(planned.id, Vec::new());
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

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
            in_production: true,
            used_min_age_years: 1,
            used_max_age_years: 10,
        }
    }

    fn ops() -> OpsRules {
        OpsRules {
            taxi_minutes: 20,
            airport_open_minute: 360,
            airport_close_minute: 1380,
        }
    }

    #[test]
    fn block_time_adds_taxi_to_airborne_time() {
        // 830 km at 830 km/h is 60 minutes airborne.
        assert_eq!(block_minutes(830, &narrowbody(), 20), 80);
        assert_eq!(block_minutes(0, &narrowbody(), 20), 20);
    }

    #[test]
    fn next_open_skips_the_night() {
        let ops = ops();
        assert_eq!(next_open(300, 0, &ops), 360);
        assert_eq!(next_open(700, 0, &ops), 700);
        assert_eq!(next_open(1400, 0, &ops), 1440 + 360);
        // One hour east of UTC: 05:00 UTC is 06:00 local.
        assert_eq!(next_open(240, 60, &ops), 300);
    }

    #[test]
    fn round_trip_waits_overnight_when_the_return_would_land_in_the_curfew() {
        let ops = ops();
        // Depart 20:00, 3 h legs, 1 h turnaround: the return would land at 03:00.
        let (out, back, arrival) = earliest_round_trip(1200, 1380, 180, 60, (0, 0), &ops).unwrap_or_default();
        assert_eq!(out, 1200);
        assert!(is_open(back, 0, &ops) && is_open(arrival, 0, &ops));
        assert!(back >= 1440 + 360 - 180 || back >= 1200 + 180 + 60);
        assert_eq!(arrival, back + 180);
        assert!(arrival > 1440);
    }

    #[test]
    fn round_trip_that_cannot_depart_in_time_is_none() {
        assert_eq!(earliest_round_trip(1390, 1380, 60, 30, (0, 0), &ops()), None);
    }
}
