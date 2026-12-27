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
//! until airports carry real time zones.
//!
//! Automatic rotations also follow the schedule of the hub they leave from
//! ([`crate::hub_schedule`]): each round trip aims for a departure window that
//! suits it, and departures queue so that no airline sends more flights off
//! an airport at once than `ops.departures_per_slot`.
//!
//! [`Command::SetRotation`]: crate::command::Command::SetRotation

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::aircraft_type::AircraftType;
use crate::airport::Airport;
use crate::cabin::AircraftConfig;
use crate::game_data::GameData;
use crate::hub_schedule::{
    DepartureSlots, FlightKind, KindWindow, WindowShares, departures_per_slot, next_in_window, windows_for,
};
use crate::ids::{AircraftId, AirlineId, AirportId, RouteId};
use crate::rules::OpsRules;
use crate::world::{Aircraft, Route, RouteClass, World};

/// Minutes in a week; rotations repeat with this period.
pub const MINUTES_PER_WEEK: i32 = DAYS_PER_WEEK * MINUTES_PER_DAY;

/// Days in a week.
const DAYS_PER_WEEK: i32 = 7;

/// Minutes in a day.
pub const MINUTES_PER_DAY: i32 = 1440;

/// How far past its departure window a flight may leave, in the order the
/// planner tries them (see [`place_with_windows`]). Unit: minutes; `None`
/// ignores the windows. Steps of the search, not a rule of the game.
const WINDOW_OVERRUNS: [Option<i32>; 4] = [Some(0), Some(60), Some(120), None];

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
pub(crate) fn is_open(utc_minute: i32, offset: i32, ops: &OpsRules) -> bool {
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
#[derive(Clone)]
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
#[derive(Clone, Copy)]
struct Task {
    /// Day of the week it is due to depart, 0 = Monday; it may leave later if no aircraft is free.
    day: i32,
    /// Index of the trip it flies in the list it is planned with.
    trip: usize,
    /// Block plus turnaround time of the round trip, for ordering. Unit: minutes.
    duration: i32,
}

/// A round trip pattern the planner places: the route it flies (`None` for
/// a route being probed that does not exist yet), its first airport and its legs.
struct Trip {
    route: Option<RouteId>,
    origin: AirportId,
    legs: Vec<TripLeg>,
    /// What decides its departure window.
    kind: FlightKind,
    /// The windows its hub's schedule gives the kind; empty = depart as early as possible.
    windows: Vec<KindWindow>,
}

/// Departure time of every leg of a round trip and the arrival of the last.
type TripTimes = (Vec<i32>, i32);

/// An aircraft that could fly a round trip.
struct Candidate {
    /// Lower is better.
    rank: (i32, bool, i32),
    /// Index in the fleet.
    index: usize,
    times: TripTimes,
}

/// What stays the same while one configuration's round trips are placed.
#[derive(Clone, Copy)]
struct Limits<'a> {
    /// Minimum turnaround of the type plus the airline's buffer. Unit: minutes.
    turnaround: i32,
    ops: &'a OpsRules,
}

impl<'a> Limits<'a> {
    fn new(aircraft_type: &AircraftType, buffer_minutes: u16, ops: &'a OpsRules) -> Limits<'a> {
        Limits {
            turnaround: aircraft_type.min_turnaround_minutes as i32 + i32::from(buffer_minutes),
            ops,
        }
    }
}

/// One configuration's automatic aircraft and the round trips they must fly.
#[derive(Default)]
struct ConfigWorkload {
    fleet: Vec<Planned>,
    trips: Vec<Trip>,
    tasks: Vec<Task>,
}

/// What an airline's round trips share while its week is planned, across
/// all its configurations.
#[derive(Clone)]
struct Timing {
    slots: DepartureSlots,
    shares: WindowShares,
}

/// One leg of a round trip being placed: block time, where it leaves from
/// and the UTC offsets of the airports it flies from and to.
#[derive(Debug, Clone, Copy)]
struct TripLeg {
    from: AirportId,
    /// Most departures per slot at `from`.
    slot_limit: u8,
    block: i32,
    from_offset: i32,
    to_offset: i32,
}

/// Departure time of every leg and the arrival of the last leg of the
/// earliest round trip that starts at or after `earliest`, or `None` if it
/// cannot start by `latest_departure`.
///
/// Each leg departs as soon as the aircraft is turned around and the
/// departure airport is open and has a free departure slot, moved later if
/// it would land in the arrival airport's curfew; the aircraft may wait
/// overnight at a stop.
fn earliest_trip(
    earliest: i32,
    latest_departure: i32,
    legs: &[TripLeg],
    turnaround: i32,
    slots: &DepartureSlots,
    ops: &OpsRules,
) -> Option<TripTimes> {
    let mut departures = Vec::with_capacity(legs.len());
    let mut ready = earliest;
    for (index, leg) in legs.iter().enumerate() {
        let mut departure = ready;
        let mut placed = false;
        // Each pass moves the departure forward to satisfy a curfew or a full slot; a few passes settle it.
        for _ in 0..8 {
            departure = next_open(departure, leg.from_offset, ops);
            if index == 0 && departure > latest_departure {
                return None;
            }
            let arrival = departure + leg.block;
            let queued = slots.next_free(leg.from, departure, leg.slot_limit);
            if queued > departure {
                departure = queued;
                continue;
            }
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
            from: AirportId(0),
            slot_limit: u8::MAX,
            block: b as i32,
            from_offset: 0,
            to_offset: 0,
        })
        .collect();
    if legs.is_empty() {
        return 0;
    }
    let turnaround = turnaround as i32;
    let slots = DepartureSlots::default();
    let mut free_at = i32::MIN;
    let mut first: Option<i32> = None;
    let mut count = 0;
    for day in 0..7 {
        let day_start = day * MINUTES_PER_DAY;
        let latest_departure = day_start + ops.airport_close_minute as i32;
        while let Some((departures, arrival)) =
            earliest_trip(free_at.max(day_start), latest_departure, &legs, turnaround, &slots, ops)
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

/// The legs of one round trip over `stops` flown by a type, with the UTC
/// offsets of the airports, in segment order (outbound, then back).
fn trip_legs(stops: &[AirportId], leg_km: &[u32], aircraft_type: &AircraftType, data: &GameData) -> Vec<TripLeg> {
    let taxi = data.rules.ops.taxi_minutes;
    let n = leg_km.len();
    (0..2 * n)
        .map(|segment| {
            let (from, to) = if segment < n {
                (segment, segment + 1)
            } else {
                (2 * n - segment, 2 * n - segment - 1)
            };
            TripLeg {
                from: stops[from],
                slot_limit: departures_per_slot(stops[from], data),
                block: block_minutes(leg_km[from.min(to)], aircraft_type, taxi) as i32,
                from_offset: utc_offset_minutes(data.airport(stops[from])),
                to_offset: utc_offset_minutes(data.airport(stops[to])),
            }
        })
        .collect()
}

/// The round trip pattern of a route, or of one being probed, flown from its
/// first airport under that airport's schedule.
fn trip_over(
    world: &World,
    data: &GameData,
    airline: AirlineId,
    route: Option<RouteId>,
    (stops, leg_km): (&[AirportId], &[u32]),
    aircraft_type: &AircraftType,
) -> Trip {
    let legs = trip_legs(stops, leg_km, aircraft_type, data);
    let hubs = &data.rules.hubs;
    let origin = stops[0];
    let destination = stops[stops.len() - 1];
    let class = RouteClass::of(leg_km.iter().sum(), &data.rules.service.route_class);
    let zone_change = utc_offset_minutes(data.airport(destination)) - utc_offset_minutes(data.airport(origin));
    let city = data.airport_city[destination.index()].map(|c| data.city(c));
    let kind = FlightKind::of(class, zone_change, city, hubs);
    let schedule = world
        .airline(airline)
        .map(|a| a.hub_schedule_at(origin))
        .unwrap_or_default();
    Trip {
        route,
        origin,
        legs,
        kind,
        windows: windows_for(schedule, kind, hubs),
    }
}

/// Block plus turnaround time of one round trip. Unit: minutes.
fn trip_duration(legs: &[TripLeg], turnaround: u32) -> i32 {
    legs.iter().map(|l| l.block).sum::<i32>() + legs.len() as i32 * turnaround as i32
}

/// `count` round trips of `trip`, spread evenly over the days of the week.
fn spread_tasks(trip: usize, count: u32, duration: i32) -> impl Iterator<Item = Task> {
    (0..count).map(move |k| Task {
        day: (k * 7 / count) as i32,
        trip,
        duration,
    })
}

/// Every configuration's automatic aircraft that can fly this month and the
/// round trips they must fly: each route's weekly round trips for the
/// configuration, minus the ones manual rotations already fly.
fn airline_workload(world: &World, data: &GameData, airline: AirlineId) -> BTreeMap<AircraftConfig, ConfigWorkload> {
    let mut manual: BTreeMap<(RouteId, AircraftConfig), u32> = BTreeMap::new();
    let mut workload: BTreeMap<AircraftConfig, ConfigWorkload> = BTreeMap::new();
    for aircraft in world.available_aircraft(airline) {
        match aircraft.rotation_mode {
            RotationMode::Manual => {
                let mut routes: Vec<RouteId> = aircraft.rotation.iter().map(|l| l.route).collect();
                routes.sort();
                routes.dedup();
                for id in routes {
                    if let Some(route) = world.route(id) {
                        *manual.entry((id, aircraft.config())).or_default() +=
                            manual_round_trips(&aircraft.rotation, route);
                    }
                }
            }
            RotationMode::Auto => workload.entry(aircraft.config()).or_default().fleet.push(Planned {
                id: aircraft.id,
                station: None,
                free_at: i32::MIN,
                first_departure: None,
                legs: Vec::new(),
            }),
        }
    }
    for route in world.open_routes(airline) {
        for assignment in &route.assignments {
            let flown = manual.get(&(route.id, assignment.config)).copied().unwrap_or(0);
            let remaining = u32::from(assignment.weekly_round_trips).saturating_sub(flown);
            let aircraft_type = data.aircraft_type(assignment.config.aircraft_type);
            let pattern = (&route.stops[..], &route.leg_km[..]);
            let planned = trip_over(world, data, airline, Some(route.id), pattern, aircraft_type);
            let duration = trip_duration(&planned.legs, aircraft_type.min_turnaround_minutes);
            let config = workload.entry(assignment.config).or_default();
            let trip = config.trips.len();
            config.trips.push(planned);
            config.tasks.extend(spread_tasks(trip, remaining, duration));
        }
    }
    workload
}

/// Places round trips on one configuration's aircraft, a day at a time,
/// longest first within a day, each on the aircraft that can depart
/// earliest. Every aircraft stays at one station, flying whole round trips
/// from it.
///
/// A round trip that fits no aircraft on its day is tried again on each
/// following day of the week, after the round trips due that day. Without
/// this, routes with one weekly round trip, which are all due on Monday,
/// could not share an aircraft that is away for several days.
///
/// # Arguments
/// * `overrun` - How long after a departure window an aircraft may still
///   leave instead of waiting for the next one (minutes); `None` ignores the windows.
///
/// # Returns
/// How many round trips of each trip (by index) fit no aircraft on any day
/// from the one they are due.
fn place_tasks(
    fleet: &mut [Planned],
    trips: &[Trip],
    tasks: &mut [Task],
    limits: Limits,
    timing: &mut Timing,
    overrun: Option<i32>,
) -> Vec<u32> {
    tasks.sort_by(|a, b| {
        a.day
            .cmp(&b.day)
            .then(b.duration.cmp(&a.duration))
            .then(trips[a.trip].route.cmp(&trips[b.trip].route))
            .then(a.trip.cmp(&b.trip))
    });
    let Limits { turnaround, ops } = limits;
    let mut unscheduled = vec![0; trips.len()];
    // Round trips that did not fit on an earlier day, longest waiting first.
    let mut late: Vec<Task> = Vec::new();
    for day in 0..DAYS_PER_WEEK {
        let due = tasks.iter().copied().filter(|t| t.day == day);
        let today: Vec<Task> = due.chain(std::mem::take(&mut late)).collect();
        for task in today {
            let trip = &trips[task.trip];
            let legs = &trip.legs;
            // The day, in the origin's local time.
            let day_start = day * MINUTES_PER_DAY - legs[0].from_offset;
            let latest_departure = day_start + ops.airport_close_minute as i32;
            // Round trips from a hub with windows share them out, so the
            // aircraft coming back from one window feed the departures of the next.
            let trip_windows = overrun.map_or(&[][..], |_| &trip.windows[..]);
            let overrun = overrun.unwrap_or(0);
            let window = timing.shares.next(trip.origin, trip.kind, trip_windows);
            let window_floor = day_start + window.map_or(0, |w| trip_windows[w].start);
            // A late window can be impossible for a route (it would land in the
            // destination's curfew); the trip then takes the day's first
            // window it can, and at last any time at all.
            let attempts = [
                (window_floor, trip_windows),
                (day_start, trip_windows),
                (day_start, &[]),
            ];
            // Any departure inside the aimed window is as good as another.
            let aimed_until = window.map_or(i32::MIN, |w| day_start + trip_windows[w].end);
            let mut best: Option<Candidate> = None;
            for (attempt, (floor, windows)) in attempts[..if window.is_some() { 3 } else { 1 }].iter().enumerate() {
                // Many aircraft are free from the same moment and would fly the same times.
                let mut last: Option<(i32, Option<TripTimes>)> = None;
                for (index, planned) in fleet.iter().enumerate() {
                    if planned.station.is_some_and(|s| s != trip.origin) {
                        continue;
                    }
                    let ready = planned.free_at.max(*floor);
                    let earliest = next_in_window(ready, day_start, latest_departure, windows, overrun);
                    if last.as_ref().is_none_or(|(moment, _)| *moment != earliest) {
                        let times = earliest_trip(earliest, latest_departure, legs, turnaround, &timing.slots, ops);
                        last = Some((earliest, times));
                    }
                    let Some(times) = last.as_ref().and_then(|(_, times)| times.as_ref()) else {
                        continue;
                    };
                    let first = planned.first_departure.unwrap_or(times.0[0]);
                    if times.1 + turnaround > first + MINUTES_PER_WEEK {
                        continue;
                    }
                    // Earliest departure after the aimed window wins; on a
                    // tie, an aircraft already based at the station, which
                    // keeps the others free for other hubs, then the
                    // earliest departure, then the lowest ID.
                    let departure = times.0[0];
                    let good_until = if attempt == 0 { aimed_until } else { i32::MIN };
                    let rank = (departure.max(good_until), planned.station.is_none(), departure);
                    if best.as_ref().is_none_or(|b| rank < b.rank) {
                        best = Some(Candidate {
                            rank,
                            index,
                            times: times.clone(),
                        });
                    }
                }
                if best.is_some() {
                    break;
                }
            }
            match best {
                Some(Candidate {
                    index,
                    times: (departures, arrival),
                    ..
                }) => {
                    if let Some(window) = window {
                        timing.shares.take(trip.origin, trip.kind, window);
                    }
                    for (leg, &departure) in legs.iter().zip(&departures) {
                        timing.slots.take(leg.from, departure);
                    }
                    let planned = &mut fleet[index];
                    planned.station = Some(trip.origin);
                    planned.first_departure.get_or_insert(departures[0]);
                    planned.free_at = arrival + turnaround;
                    if let Some(route) = trip.route {
                        for (segment, departure) in departures.iter().enumerate() {
                            planned.legs.push(RotationLeg {
                                route,
                                segment: segment as u8,
                                departure_minute: departure.rem_euclid(MINUTES_PER_WEEK) as u16,
                            });
                        }
                    }
                }
                None => late.push(task),
            }
        }
        // Stable, so round trips due on the same day stay longest first.
        late.sort_by_key(|t| t.day);
    }
    for task in late {
        unscheduled[task.trip] += 1;
    }
    unscheduled
}

/// [`place_tasks`] with as much waiting for departure windows as the fleet
/// can afford: when round trips are left over, the week is planned again
/// with more and more freedom to leave outside the windows, so that a hub's
/// schedule does not cost the airline flights its aircraft could fly.
///
/// # Returns
/// Like [`place_tasks`], for the first plan with the fewest trips left over;
/// `fleet` and `timing` are left as that plan has them.
fn place_with_windows(
    fleet: &mut Vec<Planned>,
    trips: &[Trip],
    tasks: &mut [Task],
    limits: Limits,
    timing: &mut Timing,
) -> Vec<u32> {
    let mut best: Option<(u32, Vec<Planned>, Timing, Vec<u32>)> = None;
    for overrun in WINDOW_OVERRUNS {
        let (mut tried, mut times) = (fleet.clone(), timing.clone());
        let left = place_tasks(&mut tried, trips, tasks, limits, &mut times, overrun);
        let count = left.iter().sum();
        if best.as_ref().is_none_or(|(fewest, ..)| count < *fewest) {
            best = Some((count, tried, times, left));
        }
        if count == 0 || trips.iter().all(|t| t.windows.is_empty()) {
            break;
        }
    }
    let Some((_, planned, times, left)) = best else {
        return vec![0; trips.len()];
    };
    *fleet = planned;
    *timing = times;
    left
}

/// Departure slots filled by the airline's manual rotations, which are
/// planned around, and window shares not yet given out.
fn start_timing(world: &World, data: &GameData, airline: AirlineId) -> Timing {
    let mut slots = DepartureSlots::new(data.airports.len(), &data.rules.ops);
    for aircraft in world.available_aircraft(airline) {
        if aircraft.rotation_mode != RotationMode::Manual {
            continue;
        }
        for leg in &aircraft.rotation {
            if let Some(route) = world.route(leg.route)
                && usize::from(leg.segment) < route.segment_count()
            {
                let (from, _) = route.segment_airports(usize::from(leg.segment));
                slots.take(from, i32::from(leg.departure_minute));
            }
        }
    }
    Timing {
        slots,
        shares: WindowShares::default(),
    }
}

/// The airline's turnaround buffer, 0 for an unknown airline.
fn airline_buffer(world: &World, airline: AirlineId) -> u16 {
    world.airline(airline).map_or(0, |a| a.turnaround_buffer_minutes)
}

/// Plans the weekly rotations of an airline's automatic aircraft.
///
/// For each configuration, every open route it flies needs its weekly round
/// trips for that configuration, minus the ones manual rotations of aircraft
/// of the configuration already fly. They are spread evenly over the days of
/// the week and placed one by one, longest first within a day, on the
/// aircraft that can depart earliest. One that fits no aircraft on its day
/// moves to the next day it fits. Every aircraft stays at one station,
/// flying whole round trips (all segments) from it. Round trips that fit no
/// aircraft for the rest of the week are reported as unscheduled.
///
/// Only aircraft that can fly in the current month take part.
///
/// # Determinism
/// Integer arithmetic only; configurations, routes, days and aircraft are
/// visited in a fixed order.
pub fn plan_airline(world: &World, data: &GameData, airline: AirlineId) -> AirlinePlan {
    let ops = &data.rules.ops;
    let buffer = airline_buffer(world, airline);
    let mut timing = start_timing(world, data, airline);
    let mut plan = AirlinePlan::default();
    for (config, mut work) in airline_workload(world, data, airline) {
        let aircraft_type = data.aircraft_type(config.aircraft_type);
        let limits = Limits::new(aircraft_type, buffer, ops);
        let unscheduled = place_with_windows(&mut work.fleet, &work.trips, &mut work.tasks, limits, &mut timing);
        for (trip, count) in work.trips.iter().zip(unscheduled) {
            if let (Some(route), true) = (trip.route, count > 0) {
                *plan.unscheduled.entry(route).or_default() += count;
            }
        }
        for mut planned in work.fleet {
            planned.legs.sort();
            plan.rotations.insert(planned.id, planned.legs);
        }
    }
    plan
}

/// How many more round trips a week each of some configurations' automatic
/// aircraft could fly over these stops on top of everything they already
/// fly, as [`plan_airline`] would place them.
///
/// Extra round trips, spread over the week, are added until one of them, or
/// of the round trips already planned, no longer fits. The count is found by
/// doubling and then halving the step, so it assumes that if `n` extra round
/// trips fit, fewer do too; the planner is greedy, so the answer is an
/// estimate. Aircraft on manual rotations are not counted.
///
/// # Arguments
/// * `stops` - The route's airports in order; need not be an open route.
/// * `leg_km` - Length of each leg between consecutive stops. Unit: km.
/// * `configs` - Each configuration to check with the most extra round trips to try.
///
/// # Returns
/// The extra weekly round trips that fit, one per entry of `configs`, each at
/// most its limit; 0 when the configuration's aircraft are fully used.
///
/// # Determinism
/// Integer arithmetic only; same inputs, same answer.
pub fn spare_round_trips(
    world: &World,
    data: &GameData,
    airline: AirlineId,
    stops: &[AirportId],
    leg_km: &[u32],
    configs: &[(AircraftConfig, u32)],
) -> Vec<u32> {
    if stops.len() < 2 || leg_km.len() + 1 != stops.len() {
        return vec![0; configs.len()];
    }
    let buffer = airline_buffer(world, airline);
    let mut timing = start_timing(world, data, airline);
    let mut spare = vec![0; configs.len()];
    // In the planner's order: earlier configurations take departure slots first.
    for (config, mut work) in airline_workload(world, data, airline) {
        let aircraft_type = data.aircraft_type(config.aircraft_type);
        let limits = Limits::new(aircraft_type, buffer, &data.rules.ops);
        for (answer, &(_, limit)) in spare.iter_mut().zip(configs).filter(|(_, (c, _))| *c == config) {
            if !work.fleet.is_empty() && limit > 0 {
                let probe = trip_over(world, data, airline, None, (stops, leg_km), aircraft_type);
                let duration = trip_duration(&probe.legs, aircraft_type.min_turnaround_minutes);
                *answer = spare_for_config(&mut work, &timing, limits, probe, duration, limit);
            }
        }
        place_with_windows(&mut work.fleet, &work.trips, &mut work.tasks, limits, &mut timing);
    }
    spare
}

/// [`spare_round_trips`] for one configuration's workload, which is left as it was.
fn spare_for_config(
    work: &mut ConfigWorkload,
    timing: &Timing,
    limits: Limits,
    probe: Trip,
    duration: i32,
    limit: u32,
) -> u32 {
    let index = work.trips.len();
    work.trips.push(probe);
    let unscheduled_with = |extra: u32| -> u32 {
        let mut fleet = work.fleet.clone();
        let mut tasks: Vec<Task> = work
            .tasks
            .iter()
            .copied()
            .chain(spread_tasks(index, extra, duration))
            .collect();
        place_with_windows(&mut fleet, &work.trips, &mut tasks, limits, &mut timing.clone())
            .iter()
            .sum()
    };
    let baseline = unscheduled_with(0);
    let fits = |extra: u32| unscheduled_with(extra) <= baseline;
    // Largest known count that fits, and smallest known count that does not.
    let (mut low, mut high) = (0, limit + 1);
    let mut step = 1;
    while low + step < high {
        if fits(low + step) {
            low += step;
            step *= 2;
        } else {
            high = low + step;
            break;
        }
    }
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if fits(mid) {
            low = mid;
        } else {
            high = mid;
        }
    }
    work.trips.pop();
    low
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
            departure_slot_minutes: 5,
            departures_per_slot: [3, 2, 1],
        }
    }

    fn leg(block: i32) -> TripLeg {
        TripLeg {
            from: AirportId(0),
            slot_limit: u8::MAX,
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
        let (departures, arrival) =
            earliest_trip(1200, 1380, &[leg(180), leg(180)], 60, &DepartureSlots::default(), &ops).unwrap_or_default();
        assert_eq!(departures[0], 1200);
        assert!(is_open(departures[1], 0, &ops) && is_open(arrival, 0, &ops));
        assert!(departures[1] >= 1200 + 180 + 60);
        assert_eq!(arrival, departures[1] + 180);
        assert!(arrival > 1440);
    }

    #[test]
    fn round_trip_that_cannot_depart_in_time_is_none() {
        assert_eq!(
            earliest_trip(1390, 1380, &[leg(60), leg(60)], 30, &DepartureSlots::default(), &ops()),
            None
        );
    }

    #[test]
    fn a_trip_with_a_stop_turns_around_at_every_stop() {
        let (departures, arrival) = earliest_trip(
            360,
            1380,
            &[leg(60), leg(90), leg(90), leg(60)],
            30,
            &DepartureSlots::default(),
            &ops(),
        )
        .unwrap_or_default();
        assert_eq!(departures, vec![360, 450, 570, 690]);
        assert_eq!(arrival, 750);
    }

    /// Places round trips of these legs, all due on Monday, on `aircraft` aircraft.
    fn place_on_monday(aircraft: u32, trip_legs: &[Vec<TripLeg>]) -> (Vec<Planned>, Vec<u32>) {
        let narrowbody = narrowbody();
        let mut fleet: Vec<Planned> = (0..aircraft)
            .map(|id| Planned {
                id: AircraftId(id),
                station: None,
                free_at: i32::MIN,
                first_departure: None,
                legs: Vec::new(),
            })
            .collect();
        let trips: Vec<Trip> = trip_legs
            .iter()
            .enumerate()
            .map(|(id, legs)| Trip {
                route: Some(RouteId(id as u32)),
                origin: AirportId(0),
                legs: legs.clone(),
                kind: FlightKind::Business,
                windows: Vec::new(),
            })
            .collect();
        let mut tasks: Vec<Task> = trips
            .iter()
            .enumerate()
            .flat_map(|(index, trip)| {
                spread_tasks(index, 1, trip_duration(&trip.legs, narrowbody.min_turnaround_minutes))
            })
            .collect();
        let ops = ops();
        let mut timing = Timing {
            slots: DepartureSlots::new(1, &ops),
            shares: WindowShares::default(),
        };
        let limits = Limits::new(&narrowbody, 0, &ops);
        let unscheduled = place_tasks(&mut fleet, &trips, &mut tasks, limits, &mut timing, None);
        (fleet, unscheduled)
    }

    #[test]
    fn a_trip_that_misses_its_day_flies_later_in_the_week() {
        // Each round trip keeps the aircraft away for more than a day.
        let long = vec![leg(800), leg(800)];
        let (fleet, unscheduled) = place_on_monday(1, &[long.clone(), long]);
        assert_eq!(unscheduled, vec![0, 0]);
        let departure = fleet[0]
            .legs
            .iter()
            .find(|l| l.route == RouteId(1))
            .map(|l| i32::from(l.departure_minute));
        assert!(departure.is_some_and(|d| d >= MINUTES_PER_DAY), "{departure:?}");
    }

    #[test]
    fn trips_beyond_the_week_stay_unscheduled() {
        let long = vec![leg(800), leg(800)];
        let (fleet, unscheduled) = place_on_monday(1, &vec![long; 10]);
        let missing: u32 = unscheduled.iter().sum();
        assert!(missing > 0);
        assert_eq!(fleet[0].legs.len() as u32, 2 * (10 - missing));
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
