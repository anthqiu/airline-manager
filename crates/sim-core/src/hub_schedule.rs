//! When flights leave a hub (gameplay design doc, "Scheduling": flight waves).
//!
//! Real airlines do not send every flight off at the same few moments. Each
//! kind of flight has hours that suit it: business routes want the early
//! morning and the end of the working day, holiday routes fill the hours in
//! between, and long-haul flights leave when their arrival works. Overnight
//! eastbound flights go in the evening, westbound flights around midday.
//!
//! The player picks one [`HubSchedule`] per hub. The planner
//! ([`crate::schedule`]) then sorts every round trip into a [`FlightKind`]
//! and times it into one of the schedule's departure windows. Within a window
//! departures queue: [`DepartureSlots`] caps how many flights an airline
//! schedules from one airport in any few minutes, like the runway limits of
//! coordinated airports.
//!
//! # Determinism
//! Integer arithmetic only, except comparing two city indices of the base data.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use crate::city::City;
use crate::game_data::GameData;
use crate::ids::AirportId;
use crate::importance::AirportTier;
use crate::rules::{DepartureWindow, HubRules, OpsRules};
use crate::schedule::{MINUTES_PER_DAY, MINUTES_PER_WEEK};
use crate::world::RouteClass;

/// How the planner times departures from a hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubSchedule {
    /// Aircraft leave as soon as they are ready: the most flying hours.
    #[default]
    Rolling,
    /// Business routes in the morning and after work, holiday routes in between.
    Business,
    /// Departure waves through the whole day, for connections between short routes.
    Connecting,
    /// Short routes timed to feed the midday and evening long-haul departures.
    Gateway,
}

impl<'de> Deserialize<'de> for HubSchedule {
    /// Reads a schedule by name, or the number of daily waves that save
    /// formats before 12 stored: none is [`HubSchedule::Rolling`], any other
    /// number [`HubSchedule::Connecting`].
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "snake_case")]
        enum Name {
            Rolling,
            Business,
            Connecting,
            Gateway,
        }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Stored {
            Name(Name),
            Waves(u8),
        }
        Ok(match Stored::deserialize(deserializer)? {
            Stored::Name(Name::Rolling) | Stored::Waves(0) => HubSchedule::Rolling,
            Stored::Name(Name::Business) => HubSchedule::Business,
            Stored::Name(Name::Connecting) | Stored::Waves(_) => HubSchedule::Connecting,
            Stored::Name(Name::Gateway) => HubSchedule::Gateway,
        })
    }
}

/// What decides the hours that suit a round trip from a hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FlightKind {
    /// Regional or continental, to a city people mostly visit for work.
    Business,
    /// Regional or continental, to a holiday destination.
    Leisure,
    /// Long-haul to the west: lands later the same day, or the next afternoon.
    LongHaulWest,
    /// Any other long-haul flight: overnight, landing in the morning.
    LongHaulOvernight,
}

impl FlightKind {
    /// Sorts a route from a hub into a kind.
    ///
    /// # Arguments
    /// * `class` - The route's class by length.
    /// * `zone_change` - Local time at the destination minus local time at the hub. Unit: minutes.
    /// * `destination` - The city flown to, if the airport serves one.
    pub fn of(class: RouteClass, zone_change: i32, destination: Option<&City>, rules: &HubRules) -> FlightKind {
        if class == RouteClass::LongHaul {
            let half_day = MINUTES_PER_DAY / 2;
            // The short way round the globe: Tokyo is 7 hours west of San Francisco.
            let change = (zone_change + half_day).rem_euclid(MINUTES_PER_DAY) - half_day;
            return if change <= -i32::from(rules.long_haul.westbound_min_zone_minutes) {
                FlightKind::LongHaulWest
            } else {
                FlightKind::LongHaulOvernight
            };
        }
        let is_leisure = destination.is_some_and(|c| {
            c.business_index <= rules.leisure_max_business_index
                && c.tourism_index >= rules.leisure_min_tourism_ratio * c.business_index
        });
        if is_leisure {
            FlightKind::Leisure
        } else {
            FlightKind::Business
        }
    }
}

/// A departure window as one kind of flight uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindWindow {
    /// First departure, local time. Unit: minutes after midnight.
    pub start: i32,
    /// Last planned departure, local time. Unit: minutes after midnight.
    pub end: i32,
    /// Share of the kind's flights the window gets, relative to its other windows; > 0.
    pub weight: u32,
}

/// The windows a kind of flight leaves in under a schedule, earliest first;
/// empty when aircraft leave as soon as they are ready.
pub fn windows_for(schedule: HubSchedule, kind: FlightKind, rules: &HubRules) -> Vec<KindWindow> {
    let waves: &[DepartureWindow] = match schedule {
        HubSchedule::Rolling => return Vec::new(),
        HubSchedule::Business => &rules.schedules.business,
        HubSchedule::Connecting => &rules.schedules.connecting,
        HubSchedule::Gateway => &rules.schedules.gateway,
    };
    let long_haul = |windows: &[[u16; 2]]| {
        windows
            .iter()
            .map(|&[start, end]| KindWindow {
                start: i32::from(start),
                end: i32::from(end),
                weight: 1,
            })
            .collect()
    };
    let short_haul = |weight: fn(&DepartureWindow) -> u8| {
        waves
            .iter()
            .filter(|w| weight(w) > 0)
            .map(|w| KindWindow {
                start: i32::from(w.start_minute),
                end: i32::from(w.end_minute),
                weight: u32::from(weight(w)),
            })
            .collect()
    };
    match kind {
        FlightKind::Business => short_haul(|w| w.business),
        FlightKind::Leisure => short_haul(|w| w.leisure),
        FlightKind::LongHaulWest => long_haul(&rules.long_haul.westbound_windows),
        FlightKind::LongHaulOvernight => long_haul(&rules.long_haul.overnight_windows),
    }
}

/// The first moment at or after `earliest` inside one of the windows, if
/// that is by `latest_departure`; otherwise (or without windows) `earliest`.
///
/// # Arguments
/// * `day_start` - Local midnight at the hub. Unit: minutes from Monday 00:00 UTC.
/// * `overrun` - How long after a window's end a flight may still leave instead of
///   waiting for the next one. Unit: minutes.
pub(crate) fn next_in_window(
    earliest: i32,
    day_start: i32,
    latest_departure: i32,
    windows: &[KindWindow],
    overrun: i32,
) -> i32 {
    let day = (earliest - day_start).div_euclid(MINUTES_PER_DAY).max(0);
    (day..=day + 1)
        .flat_map(|day| windows.iter().map(move |w| (day_start + day * MINUTES_PER_DAY, w)))
        .find(|(midnight, w)| earliest <= midnight + w.end + overrun)
        .map(|(midnight, w)| earliest.max(midnight + w.start))
        .filter(|&departure| departure <= latest_departure)
        .unwrap_or(earliest)
}

/// Shares the flights of each kind out over their windows by weight.
#[derive(Debug, Clone, Default)]
pub(crate) struct WindowShares {
    /// Flights per window so far, by hub and kind.
    taken: BTreeMap<(AirportId, FlightKind), Vec<u32>>,
}

impl WindowShares {
    /// The window furthest behind its share; the earliest on a tie. `None` without windows.
    pub(crate) fn next(&self, hub: AirportId, kind: FlightKind, windows: &[KindWindow]) -> Option<usize> {
        let taken = self.taken.get(&(hub, kind));
        let count = |w: usize| taken.and_then(|t| t.get(w)).copied().unwrap_or(0);
        // Compares (count + 1) / weight without dividing.
        (0..windows.len()).max_by(|&a, &b| {
            let left = (count(b) + 1) * windows[a].weight;
            let right = (count(a) + 1) * windows[b].weight;
            left.cmp(&right).then(Reverse(a).cmp(&Reverse(b)))
        })
    }

    /// Records that a flight was given a window.
    pub(crate) fn take(&mut self, hub: AirportId, kind: FlightKind, window: usize) {
        let counts = self.taken.entry((hub, kind)).or_default();
        if counts.len() <= window {
            counts.resize(window + 1, 0);
        }
        counts[window] += 1;
    }
}

/// Most departures an airline schedules from an airport per slot.
pub(crate) fn departures_per_slot(airport: AirportId, data: &GameData) -> u8 {
    let [top, major, other] = data.rules.ops.departures_per_slot;
    match data.airport_importance[airport.index()].tier {
        AirportTier::WorldTop => top,
        AirportTier::WorldMajor => major,
        AirportTier::Other => other,
    }
}

/// One airline's departures through the week, counted per airport in slots
/// of a few minutes, so that the planner can keep each slot under its limit.
#[derive(Debug, Clone, Default)]
pub(crate) struct DepartureSlots {
    /// Slot length. Unit: minutes; 0 when departures are not limited.
    slot_minutes: i32,
    /// Departures per slot of the week by airport index; empty for an airport without any.
    counts: Vec<Vec<u8>>,
}

impl DepartureSlots {
    /// No departures yet.
    pub(crate) fn new(airports: usize, ops: &OpsRules) -> DepartureSlots {
        DepartureSlots {
            slot_minutes: i32::from(ops.departure_slot_minutes),
            counts: vec![Vec::new(); airports],
        }
    }

    fn slot(&self, minute: i32) -> usize {
        (minute.rem_euclid(MINUTES_PER_WEEK) / self.slot_minutes) as usize
    }

    /// The first moment at or after `minute` whose slot has fewer than
    /// `limit` departures. A flight moved out of a full slot leaves at the
    /// start of a later one.
    ///
    /// # Returns
    /// `minute` itself if every slot of the following day is full.
    pub(crate) fn next_free(&self, airport: AirportId, minute: i32, limit: u8) -> i32 {
        let Some(counts) = self.counts.get(airport.index()).filter(|c| !c.is_empty()) else {
            return minute;
        };
        let mut departure = minute;
        while departure < minute + MINUTES_PER_DAY {
            if counts[self.slot(departure)] < limit {
                return departure;
            }
            departure += self.slot_minutes - departure.rem_euclid(self.slot_minutes);
        }
        minute
    }

    /// Records a departure.
    pub(crate) fn take(&mut self, airport: AirportId, minute: i32) {
        if self.slot_minutes == 0 {
            return;
        }
        let slot = self.slot(minute);
        if let Some(counts) = self.counts.get_mut(airport.index()) {
            if counts.is_empty() {
                counts.resize((MINUTES_PER_WEEK / self.slot_minutes) as usize, 0);
            }
            counts[slot] = counts[slot].saturating_add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::tests::hub_rules;

    fn window(start: i32, end: i32, weight: u32) -> KindWindow {
        KindWindow { start, end, weight }
    }

    #[test]
    fn long_haul_kind_follows_the_short_way_round() {
        let rules = hub_rules();
        let kind = |hours: i32| FlightKind::of(RouteClass::LongHaul, hours * 60, None, &rules);
        assert_eq!(kind(5), FlightKind::LongHaulOvernight, "New York to London");
        assert_eq!(kind(-6), FlightKind::LongHaulWest, "Paris to New York");
        assert_eq!(kind(17), FlightKind::LongHaulWest, "San Francisco to Tokyo");
        assert_eq!(kind(-17), FlightKind::LongHaulOvernight, "Tokyo to San Francisco");
        assert_eq!(kind(1), FlightKind::LongHaulOvernight, "Houston to Lima");
    }

    #[test]
    fn a_flight_waits_for_its_window_but_leaves_at_once_inside_it() {
        let windows = [window(420, 480, 1), window(1000, 1100, 1)];
        assert_eq!(next_in_window(300, 0, 1380, &windows, 0), 420);
        assert_eq!(next_in_window(450, 0, 1380, &windows, 0), 450);
        assert_eq!(next_in_window(600, 0, 1380, &windows, 0), 1000);
        // After the last window of the day it does not wait for tomorrow.
        assert_eq!(next_in_window(1200, 0, 1380, &windows, 0), 1200);
        assert_eq!(next_in_window(1200, 0, 1380, &[], 0), 1200);
        // With an overrun a late aircraft need not wait for the next window.
        assert_eq!(next_in_window(500, 0, 1380, &windows, 30), 500);
        assert_eq!(next_in_window(520, 0, 1380, &windows, 30), 1000);
    }

    #[test]
    fn windows_fill_by_weight() {
        let windows = [window(0, 1, 3), window(2, 3, 1)];
        let mut shares = WindowShares::default();
        let mut count = [0; 2];
        for _ in 0..40 {
            let w = shares.next(AirportId(0), FlightKind::Business, &windows).unwrap_or(9);
            shares.take(AirportId(0), FlightKind::Business, w);
            count[w] += 1;
        }
        assert_eq!(count, [30, 10]);
        assert_eq!(shares.next(AirportId(0), FlightKind::Business, &[]), None);
    }

    #[test]
    fn a_full_slot_moves_the_next_departure_to_the_next_slot() {
        let mut slots = DepartureSlots {
            slot_minutes: 5,
            counts: vec![Vec::new(); 2],
        };
        let hub = AirportId(1);
        for _ in 0..2 {
            assert_eq!(slots.next_free(hub, 422, 2), 422);
            slots.take(hub, 422);
        }
        assert_eq!(slots.next_free(hub, 421, 2), 425);
        assert_eq!(slots.next_free(AirportId(0), 421, 2), 421, "other airports are free");
        // The week repeats: the same slot a week later is just as full.
        assert_eq!(slots.next_free(hub, 421 + MINUTES_PER_WEEK, 2), 425 + MINUTES_PER_WEEK);
    }

    #[test]
    fn old_wave_counts_read_as_schedules() {
        let read = |text: &str| serde_json::from_str::<HubSchedule>(text).ok();
        assert_eq!(read("0"), Some(HubSchedule::Rolling));
        assert_eq!(read("4"), Some(HubSchedule::Connecting));
        assert_eq!(read("\"gateway\""), Some(HubSchedule::Gateway));
        assert_eq!(read("\"other\""), None);
    }
}
