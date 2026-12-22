//! Delays, technical failures and cancellations (turn pipeline stage 8).
//!
//! Every leg the month's rotations fly is simulated in time order along its
//! aircraft (program design doc, "Delay propagation"):
//!
//! ```text
//! delay = max(0, previous arrival delay - slack) + primary delay + technical delay
//! arrival delay = max(0, delay - en-route recovery)
//! ```
//!
//! * The **slack** before a leg is the time between the previous leg's
//!   scheduled arrival plus the type's minimum turnaround and this leg's
//!   scheduled departure. The planner's turnaround buffer and overnight
//!   stops add slack; back-to-back flying has none.
//! * A **primary delay** (weather, air traffic control, ground handling)
//!   happens with `primary_delay_probability`, scaled up at congested
//!   airports by map tier, and is log-normal in length.
//! * A **technical failure** gets likelier with the aircraft's age. A spare
//!   aircraft of the same type (one that can fly but has no legs this month)
//!   takes over with a short swap delay; otherwise the leg waits for the repair.
//! * A leg is **cancelled** when its delay reaches `cancel_after_minutes` or
//!   it would depart or land in an airport's night curfew. Its passengers are
//!   rebooked (the airline keeps the fare and pays compensation), and the
//!   aircraft's next leg starts without the delay: the airline recovers the
//!   rotation by cancelling.
//!
//! Block times are padded, so a late leg wins back up to
//! `en_route_recovery_minutes` in the air. A leg counts as on time when it
//! arrives at most `on_time_minutes` late, and its arrival delay is what
//! the next leg inherits.
//!
//! # Determinism
//! One random stream ([`Stage::Operations`](crate::rng::Stage::Operations))
//! is drawn from airline by airline and aircraft by aircraft in ID order, legs
//! in time order. Log-normal delays use `libm::exp`.

use std::collections::BTreeMap;

use rand_chacha::ChaCha8Rng;

use crate::events::Disruptions;
use crate::game_data::GameData;
use crate::ids::{AircraftTypeId, AirportId, RouteId};
use crate::importance::AirportTier;
use crate::rng::{standard_normal, unit_f64};
use crate::rules::OperationsRules;
use crate::schedule::{MINUTES_PER_DAY, MINUTES_PER_WEEK, is_open, segment_block_minutes, utc_offset_minutes};
use crate::world::World;

/// What happened to the legs of one route segment, or of one airline, in a month.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LegStats {
    /// Legs that flew.
    pub flown: u32,
    /// Legs that arrived at most `on_time_minutes` late.
    pub on_time: u32,
    /// Legs cancelled.
    pub cancelled: u32,
    /// Minutes of arrival delay beyond `on_time_minutes`, summed over the legs that flew.
    pub excess_delay_minutes: u64,
    /// Technical failures, whether a spare covered them or not.
    pub technical_failures: u32,
    /// Technical failures a spare aircraft covered.
    pub spare_swaps: u32,
    /// Legs a random event cancelled (part of `cancelled`).
    pub event_cancelled: u32,
}

impl LegStats {
    /// Adds the counts of `other`.
    pub fn add(&mut self, other: &LegStats) {
        self.flown += other.flown;
        self.on_time += other.on_time;
        self.cancelled += other.cancelled;
        self.excess_delay_minutes += other.excess_delay_minutes;
        self.technical_failures += other.technical_failures;
        self.spare_swaps += other.spare_swaps;
        self.event_cancelled += other.event_cancelled;
    }

    /// Legs scheduled: flown plus cancelled.
    pub fn scheduled(&self) -> u32 {
        self.flown + self.cancelled
    }

    /// Share of scheduled legs that flew on time, in basis points; 10000
    /// when nothing was scheduled.
    pub fn on_time_bp(&self) -> u32 {
        (u64::from(self.on_time) * 10000)
            .checked_div(u64::from(self.scheduled()))
            .map_or(10000, |v| v as u32)
    }

    /// Share of scheduled legs cancelled, in basis points.
    pub fn cancelled_bp(&self) -> u32 {
        (u64::from(self.cancelled) * 10000)
            .checked_div(u64::from(self.scheduled()))
            .unwrap_or(0) as u32
    }

    /// Share of scheduled legs the airline itself cancelled, in basis
    /// points: legs random events cancelled count neither here nor in the
    /// total, since passengers do not blame the airline for them.
    pub fn own_cancelled_bp(&self) -> u32 {
        (u64::from(self.cancelled - self.event_cancelled) * 10000)
            .checked_div(u64::from(self.scheduled() - self.event_cancelled))
            .unwrap_or(0) as u32
    }

    /// Share of the legs not cancelled by random events that flew on time,
    /// in basis points; 10000 when there were none.
    pub fn own_on_time_bp(&self) -> u32 {
        (u64::from(self.on_time) * 10000)
            .checked_div(u64::from(self.scheduled() - self.event_cancelled))
            .map_or(10000, |v| v as u32)
    }
}

/// The month's operations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MonthOperations {
    /// By route and segment.
    pub segments: BTreeMap<(RouteId, u8), LegStats>,
    /// By airline, indexed by [`AirlineId`](crate::ids::AirlineId).
    pub airlines: Vec<LegStats>,
}

/// One leg occurrence of an aircraft's month, in time order.
struct Occurrence {
    route: RouteId,
    segment: u8,
    /// Scheduled departure. Unit: minutes from the start of the month (UTC).
    departure: i32,
    block: i32,
    from_offset: i32,
    to_offset: i32,
    congestion: f64,
    from: AirportId,
    to: AirportId,
}

/// Simulates the month's flying of every operating airline.
///
/// # Arguments
/// * `world` - The world after stage 5: rotations are this month's.
/// * `days` - Days in the month.
/// * `disruptions` - Airports random events close this month.
/// * `rng` - The operations stream.
///
/// # Determinism
/// See the module docs.
pub fn simulate_month(
    world: &World,
    data: &GameData,
    days: u32,
    disruptions: &Disruptions,
    rng: &mut ChaCha8Rng,
) -> MonthOperations {
    let rules = &data.rules.operations;
    let ops = &data.rules.ops;
    let month_minutes = days as i32 * MINUTES_PER_DAY;
    let mut result = MonthOperations {
        segments: BTreeMap::new(),
        airlines: vec![LegStats::default(); world.airlines.len()],
    };
    for airline in &world.airlines {
        if airline.bankrupt {
            continue;
        }
        // Spare aircraft by type: they can fly this month but have no legs.
        let mut spare_swaps: BTreeMap<AircraftTypeId, u32> = BTreeMap::new();
        for a in world.available_aircraft(airline.id) {
            if a.rotation.is_empty() {
                *spare_swaps.entry(a.aircraft_type).or_default() += rules.spare_swaps_per_month;
            }
        }
        for aircraft in world.available_aircraft(airline.id) {
            if aircraft.rotation.is_empty() {
                continue;
            }
            let aircraft_type = data.aircraft_type(aircraft.aircraft_type);
            let turnaround = aircraft_type.min_turnaround_minutes as i32;
            let failure_probability = rules.technical_failure_probability
                + rules.technical_failure_per_year * f64::from(aircraft.age_months) / 12.0;
            // The rotation's legs, repeated every week of the month.
            let mut legs: Vec<Occurrence> = Vec::new();
            for week in 0..days.div_ceil(7) as i32 {
                for leg in &aircraft.rotation {
                    let departure = week * MINUTES_PER_WEEK + i32::from(leg.departure_minute);
                    if departure >= month_minutes {
                        continue;
                    }
                    let Some(route) = world.route(leg.route) else {
                        continue;
                    };
                    let segment = usize::from(leg.segment);
                    if segment >= route.segment_count() {
                        continue;
                    }
                    let (from, to) = route.segment_airports(segment);
                    let (from, to) = (data.airport(from), data.airport(to));
                    legs.push(Occurrence {
                        route: leg.route,
                        segment: leg.segment,
                        departure,
                        block: segment_block_minutes(route, segment, aircraft_type, data) as i32,
                        from_offset: utc_offset_minutes(from),
                        to_offset: utc_offset_minutes(to),
                        congestion: congestion(data.airport_importance[from.id.index()].tier, rules),
                        from: from.id,
                        to: to.id,
                    });
                }
            }
            legs.sort_by_key(|l| l.departure);
            let mut carried = 0i32;
            for (i, leg) in legs.iter().enumerate() {
                let mut stats = LegStats::default();
                // A closed airport cancels the leg before anything else; the
                // draw happens only under a closure, so months without events
                // use the stream as before.
                let closed = disruptions.cancel_chance(leg.from, leg.to, leg.departure);
                if closed > 0.0 && unit_f64(rng) < closed {
                    stats.cancelled = 1;
                    stats.event_cancelled = 1;
                    carried = 0;
                    result.segments.entry((leg.route, leg.segment)).or_default().add(&stats);
                    result.airlines[airline.id.index()].add(&stats);
                    continue;
                }
                let mut delay = carried;
                if unit_f64(rng) < rules.primary_delay_probability * leg.congestion {
                    let minutes = rules.primary_delay_median_minutes
                        * libm::exp(rules.primary_delay_sigma * standard_normal(rng));
                    delay += minutes.round() as i32;
                }
                if unit_f64(rng) < failure_probability {
                    stats.technical_failures = 1;
                    match spare_swaps.get_mut(&aircraft.aircraft_type).filter(|n| **n > 0) {
                        Some(left) => {
                            *left -= 1;
                            stats.spare_swaps = 1;
                            delay += rules.spare_swap_delay_minutes as i32;
                        }
                        None => delay += rules.technical_failure_delay_minutes as i32,
                    }
                }
                let departure = leg.departure + delay;
                let cancelled = delay >= rules.cancel_after_minutes as i32
                    || (delay > 0
                        && (!is_open(departure, leg.from_offset, ops)
                            || !is_open(departure + leg.block, leg.to_offset, ops)));
                if cancelled {
                    stats.cancelled = 1;
                    carried = 0;
                } else {
                    stats.flown = 1;
                    // Padded block times win back a few minutes in the air.
                    let arrival_delay = (delay - rules.en_route_recovery_minutes as i32).max(0);
                    let late = arrival_delay - rules.on_time_minutes as i32;
                    if late <= 0 {
                        stats.on_time = 1;
                    } else {
                        stats.excess_delay_minutes = late as u64;
                    }
                    carried = match legs.get(i + 1) {
                        Some(next) => {
                            let slack = next.departure - (leg.departure + leg.block + turnaround);
                            (arrival_delay - slack.max(0)).max(0)
                        }
                        None => 0,
                    };
                }
                result.segments.entry((leg.route, leg.segment)).or_default().add(&stats);
                result.airlines[airline.id.index()].add(&stats);
            }
        }
    }
    result
}

/// Multiplier of the primary delay probability at an airport of this tier.
fn congestion(tier: AirportTier, rules: &OperationsRules) -> f64 {
    match tier {
        AirportTier::WorldTop => rules.congestion_multiplier[0],
        AirportTier::WorldMajor => rules.congestion_multiplier[1],
        AirportTier::Other => rules.congestion_multiplier[2],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_time_share_counts_cancellations_as_late() {
        let stats = LegStats {
            flown: 8,
            on_time: 6,
            cancelled: 2,
            ..LegStats::default()
        };
        assert_eq!(stats.on_time_bp(), 6000);
        assert_eq!(stats.cancelled_bp(), 2000);
        assert_eq!(LegStats::default().on_time_bp(), 10000);
    }
}
