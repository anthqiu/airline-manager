//! Aircraft scheduling (turn pipeline stage 5).
//!
//! Every aircraft has a weekly rotation: a list of legs with departure times
//! that repeats every week of the month (gameplay design doc, "Route and
//! aircraft scheduling"). A rotation is either:
//!
//! * **manual**: set by the player with [`Command::SetRotation`] and checked
//!   by [`check_rotation`] against the hard constraints, or
//! * **automatic** (semi-automatic in the design doc): the player only sets
//!   each route's configurations and weekly round trips, and [`plan_airline`]
//!   builds the rotations of the airline's automatic aircraft every month.
//!
//! A leg flies one segment of a route. A route with stops `[A, B, C]` has the
//! segments A-B, B-C, C-B and B-A, numbered in that order; one round trip
//! flies them all, waiting at least the minimum turnaround at every stop.
//!
//! Hard constraints, for both kinds:
//!
//! * block time = distance / cruise speed + taxi time ([`block_minutes`]);
//! * consecutive legs connect: each leg departs from where the previous one
//!   arrived, and the rotation ends where it starts so it can repeat weekly;
//! * at least the type's minimum turnaround between legs;
//! * no departure or arrival during the night curfew (`[ops]` in
//!   `rules.toml`), in the airport's local time;
//! * the aircraft's configuration is one of the route's, which also
//!   enforces range.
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
use crate::cabin::AircraftConfig;
use crate::game_data::GameData;
use crate::ids::{AircraftId, AirlineId, AirportId, RouteId};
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
    /// From the route's first stop towards its last.
    Out,
    /// From the route's last stop back towards its first.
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
    /// The route segment flown, in round-trip order (see [`Route`]).
    pub segment: u8,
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
    /// The route has no such segment.
    #[error("leg {leg}: route {route:?} has no segment {segment}")]
    UnknownSegment {
        /// Index of the leg in departure order.
        leg: usize,
        /// The route.
        route: RouteId,
        /// The segment asked for.
        segment: u8,
    },
    /// The aircraft's configuration does not fly the route.
    #[error("leg {leg}: route {route:?} is not flown by this aircraft's configuration")]
    WrongConfiguration {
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

/// Block time of one segment of `route` flown by a type. Unit: minutes.
pub fn segment_block_minutes(route: &Route, segment: usize, aircraft_type: &AircraftType, data: &GameData) -> u32 {
    block_minutes(route.segment_km(segment), aircraft_type, data.rules.ops.taxi_minutes)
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
    let aircraft_type = data.aircraft_type(aircraft.aircraft_type);
    let turnaround = aircraft_type.min_turnaround_minutes as i32;
    let config = aircraft.config();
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
        let segment = usize::from(l.segment);
        if segment >= route.segment_count() {
            return Err(RotationError::UnknownSegment {
                leg,
                route: l.route,
                segment: l.segment,
            });
        }
        if !route.is_flown_by(&config) {
            return Err(RotationError::WrongConfiguration { leg, route: l.route });
        }
        let (from, to) = route.segment_airports(segment);
        let departure = i32::from(l.departure_minute);
        let arrival = departure + segment_block_minutes(route, segment, aircraft_type, data) as i32;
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

/// Weekly departures per route segment of one aircraft's rotation.
pub fn rotation_counts(rotation: &[RotationLeg]) -> BTreeMap<(RouteId, u8), u32> {
    let mut counts = BTreeMap::new();
    for leg in rotation {
        *counts.entry((leg.route, leg.segment)).or_default() += 1;
    }
    counts
}

/// Round trips per week a manual rotation flies on a route: the fewest
/// departures of any of the route's segments.
fn manual_round_trips(rotation: &[RotationLeg], route: &Route) -> u32 {
    let counts = rotation_counts(rotation);
    (0..route.segment_count())
        .map(|s| counts.get(&(route.id, s as u8)).copied().unwrap_or(0))
        .min()
        .unwrap_or(0)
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

/// One leg of a round trip being placed: block time and the UTC offsets of
/// the airports it flies from and to.
#[derive(Debug, Clone, Copy)]
struct TripLeg {
    block: i32,
    from_offset: i32,
    to_offset: i32,
}

/// Departure time of every leg and the arrival of the last leg of the
/// earliest round trip that starts at or after `earliest`, or `None` if it
/// cannot start by `latest_departure`.
///
/// Each leg departs as soon as the aircraft is turned around and the
/// departure airport is open, moved later if it would land in the arrival
/// airport's curfew; the aircraft may wait overnight at a stop.
fn earliest_trip(
    earliest: i32,
    latest_departure: i32,
    legs: &[TripLeg],
    turnaround: i32,
    ops: &OpsRules,
) -> Option<(Vec<i32>, i32)> {
    let mut departures = Vec::with_capacity(legs.len());
    let mut ready = earliest;
    for (index, leg) in legs.iter().enumerate() {
        let mut departure = ready;
        let mut placed = false;
        // Each pass moves the departure forward to satisfy one curfew; a few passes settle it.
        for _ in 0..8 {
            departure = next_open(departure, leg.from_offset, ops);
            if index == 0 && departure > latest_departure {
                return None;
            }
            let arrival = departure + leg.block;
            if is_open(arrival, leg.to_offset, ops) {
                placed = true;
                break;
            }
            departure = next_open(arrival, leg.to_offset, ops) - leg.block;
        }
        if !placed {
            return None;
        }
        departures.push(departure);
        ready = departure + leg.block + turnaround;
    }
    let arrival = ready - turnaround;
    Some((departures, arrival))
}

/// Round trips one aircraft can fly per week on a route, as the planner
/// would place them back to back from one station.
///
/// All airports are assumed to share a time zone, so this is an estimate
/// for routes that cross zones. Unlike a "fits in one day" rule it counts
/// long-haul round trips that span several days.
///
/// # Arguments
/// * `blocks` - Block minutes of each leg of one round trip, in flying order.
/// * `turnaround` - Minimum turnaround of the type, in minutes.
/// * `ops` - Curfew hours.
///
/// # Determinism
/// Integer arithmetic only.
pub fn weekly_round_trip_capacity(blocks: &[u32], turnaround: u32, ops: &OpsRules) -> u32 {
    let legs: Vec<TripLeg> = blocks
        .iter()
        .map(|&b| TripLeg {
            block: b as i32,
            from_offset: 0,
            to_offset: 0,
        })
        .collect();
    if legs.is_empty() {
        return 0;
    }
    let turnaround = turnaround as i32;
    let mut free_at = i32::MIN;
    let mut first: Option<i32> = None;
    let mut count = 0;
    for day in 0..7 {
        let day_start = day * MINUTES_PER_DAY;
        let latest_departure = day_start + ops.airport_close_minute as i32;
        while let Some((departures, arrival)) =
            earliest_trip(free_at.max(day_start), latest_departure, &legs, turnaround, ops)
        {
            if arrival + turnaround > first.unwrap_or(departures[0]) + MINUTES_PER_WEEK {
                return count;
            }
            first.get_or_insert(departures[0]);
            free_at = arrival + turnaround;
            count += 1;
        }
    }
    count
}

/// Block minutes of every segment of one round trip of `route` by a type, in segment order.
pub fn round_trip_blocks(route: &Route, aircraft_type: &AircraftType, data: &GameData) -> Vec<u32> {
    leg_round_trip_blocks(&route.leg_km, aircraft_type, data)
}

/// Block times of a round trip over legs of these lengths, in round-trip
/// order: the legs outbound, then back in reverse. Unit: minutes.
pub fn leg_round_trip_blocks(leg_km: &[u32], aircraft_type: &AircraftType, data: &GameData) -> Vec<u32> {
    let taxi = data.rules.ops.taxi_minutes;
    leg_km
        .iter()
        .chain(leg_km.iter().rev())
        .map(|&km| block_minutes(km, aircraft_type, taxi))
        .collect()
}

/// Plans the weekly rotations of an airline's automatic aircraft.
///
/// For each configuration, every open route it flies needs its weekly round
/// trips for that configuration, minus the ones manual rotations of aircraft
/// of the configuration already fly. They are spread evenly over the days of
/// the week and placed one by one, longest first within a day, on the
/// aircraft that can depart earliest. Every aircraft stays at one station,
/// flying whole round trips (all segments) from it. Round trips that fit no
/// aircraft are reported as unscheduled.
///
/// Only aircraft that can fly in the current month take part.
///
/// # Determinism
/// Integer arithmetic only; configurations, routes, days and aircraft are
/// visited in a fixed order.
pub fn plan_airline(world: &World, data: &GameData, airline: AirlineId) -> AirlinePlan {
    let ops = &data.rules.ops;
    let mut manual: BTreeMap<(RouteId, AircraftConfig), u32> = BTreeMap::new();
    let mut auto_by_config: BTreeMap<AircraftConfig, Vec<Planned>> = BTreeMap::new();
    for aircraft in world.available_aircraft(airline) {
        match aircraft.rotation_mode {
            RotationMode::Manual => {
                let mut routes: Vec<RouteId> = aircraft.rotation.iter().map(|l| l.route).collect();
                routes.dedup();
                routes.sort();
                routes.dedup();
                for id in routes {
                    if let Some(route) = world.route(id) {
                        *manual.entry((id, aircraft.config())).or_default() +=
                            manual_round_trips(&aircraft.rotation, route);
                    }
                }
            }
            RotationMode::Auto => auto_by_config.entry(aircraft.config()).or_default().push(Planned {
                id: aircraft.id,
                station: None,
                free_at: i32::MIN,
                first_departure: None,
                legs: Vec::new(),
            }),
        }
    }

    let mut plan = AirlinePlan::default();
    let mut tasks_by_config: BTreeMap<AircraftConfig, Vec<Task>> = BTreeMap::new();
    for route in world.open_routes(airline) {
        for assignment in &route.assignments {
            let flown = manual.get(&(route.id, assignment.config)).copied().unwrap_or(0);
            let remaining = u32::from(assignment.weekly_round_trips).saturating_sub(flown);
            let aircraft_type = data.aircraft_type(assignment.config.aircraft_type);
            let blocks: u32 = round_trip_blocks(route, aircraft_type, data).iter().sum();
            let duration = (blocks + route.segment_count() as u32 * aircraft_type.min_turnaround_minutes) as i32;
            let tasks = tasks_by_config.entry(assignment.config).or_default();
            for k in 0..remaining {
                tasks.push(Task {
                    day: (k * 7 / remaining) as i32,
                    route: route.id,
                    duration,
                });
            }
        }
    }

    for (config, mut tasks) in tasks_by_config {
        tasks.sort_by(|a, b| {
            a.day
                .cmp(&b.day)
                .then(b.duration.cmp(&a.duration))
                .then(a.route.cmp(&b.route))
        });
        let mut fleet = auto_by_config.remove(&config).unwrap_or_default();
        let aircraft_type = data.aircraft_type(config.aircraft_type);
        let turnaround = aircraft_type.min_turnaround_minutes as i32;
        for task in &tasks {
            let route = &world.routes[task.route.index()];
            let legs: Vec<TripLeg> = (0..route.segment_count())
                .map(|s| {
                    let (from, to) = route.segment_airports(s);
                    TripLeg {
                        block: segment_block_minutes(route, s, aircraft_type, data) as i32,
                        from_offset: utc_offset_minutes(data.airport(from)),
                        to_offset: utc_offset_minutes(data.airport(to)),
                    }
                })
                .collect();
            // The task's day, in the origin's local time.
            let day_start = task.day * MINUTES_PER_DAY - legs[0].from_offset;
            let latest_departure = day_start + ops.airport_close_minute as i32;
            let mut best: Option<(i32, usize, (Vec<i32>, i32))> = None;
            for (index, planned) in fleet.iter().enumerate() {
                if planned.station.is_some_and(|s| s != route.origin()) {
                    continue;
                }
                let earliest = planned.free_at.max(day_start);
                let Some(times) = earliest_trip(earliest, latest_departure, &legs, turnaround, ops) else {
                    continue;
                };
                let first = planned.first_departure.unwrap_or(times.0[0]);
                if times.1 + turnaround > first + MINUTES_PER_WEEK {
                    continue;
                }
                // Earliest departure wins; on a tie, an aircraft already
                // based at the station, then the lowest ID.
                let rank = (times.0[0], planned.station.is_none() as usize);
                if best
                    .as_ref()
                    .is_none_or(|(t, i, _)| rank < (*t, fleet[*i].station.is_none() as usize))
                {
                    best = Some((times.0[0], index, times));
                }
            }
            match best {
                Some((_, index, (departures, arrival))) => {
                    let planned = &mut fleet[index];
                    planned.station = Some(route.origin());
                    planned.first_departure.get_or_insert(departures[0]);
                    planned.free_at = arrival + turnaround;
                    for (segment, departure) in departures.iter().enumerate() {
                        planned.legs.push(RotationLeg {
                            route: route.id,
                            segment: segment as u8,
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
    for fleet in auto_by_config.into_values() {
        for planned in fleet {
            plan.rotations.insert(planned.id, Vec::new());
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aircraft_type::tests::narrowbody;

    fn ops() -> OpsRules {
        OpsRules {
            taxi_minutes: 20,
            airport_open_minute: 360,
            airport_close_minute: 1380,
        }
    }

    fn leg(block: i32) -> TripLeg {
        TripLeg {
            block,
            from_offset: 0,
            to_offset: 0,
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
        let (departures, arrival) = earliest_trip(1200, 1380, &[leg(180), leg(180)], 60, &ops).unwrap_or_default();
        assert_eq!(departures[0], 1200);
        assert!(is_open(departures[1], 0, &ops) && is_open(arrival, 0, &ops));
        assert!(departures[1] >= 1200 + 180 + 60);
        assert_eq!(arrival, departures[1] + 180);
        assert!(arrival > 1440);
    }

    #[test]
    fn round_trip_that_cannot_depart_in_time_is_none() {
        assert_eq!(earliest_trip(1390, 1380, &[leg(60), leg(60)], 30, &ops()), None);
    }

    #[test]
    fn a_trip_with_a_stop_turns_around_at_every_stop() {
        let (departures, arrival) =
            earliest_trip(360, 1380, &[leg(60), leg(90), leg(90), leg(60)], 30, &ops()).unwrap_or_default();
        assert_eq!(departures, vec![360, 450, 570, 690]);
        assert_eq!(arrival, 750);
    }

    #[test]
    fn stops_cut_weekly_capacity() {
        let ops = ops();
        let direct = weekly_round_trip_capacity(&[120, 120], 30, &ops);
        let with_stop = weekly_round_trip_capacity(&[60, 60, 60, 60], 30, &ops);
        assert!(with_stop <= direct);
        assert!(direct > 0);
    }
}
