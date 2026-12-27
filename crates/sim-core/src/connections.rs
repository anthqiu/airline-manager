//! Connecting itineraries at hubs (gameplay design doc, "Route planning":
//! "via a hub (connection demand generated automatically)").
//!
//! In stage 5, after the month's rotations are known, each airline's weekly
//! flights are matched at its hubs (the home base and the hubs it named,
//! see [`Airline::is_hub`](crate::world::Airline::is_hub)): a flight into
//! the hub connects to a flight of another route out of it when the onward
//! flight leaves `hubs.min_connection_minutes` to
//! `hubs.max_connection_minutes` after the arrival. One change of aircraft,
//! one airline. Each pair of route segments with at least one such
//! connection becomes a [`Link`]; the turn pipeline turns links into
//! services of the market between their ends, which compete in stages 6 and
//! 7 like direct services but only fill the seats direct passengers leave.
//!
//! # Determinism
//! Pure function of the weekly legs; groups are kept in `BTreeMap`s.

use std::collections::BTreeMap;

use crate::hub_schedule::HubSchedule;
use crate::ids::AirportId;
use crate::query::current_rotations;
use crate::rules::HubRules;
use crate::schedule::{MINUTES_PER_DAY, utc_offset_minutes};

/// Minutes in a week, the period of every rotation.
const WEEK_MINUTES: i32 = 7 * 24 * 60;

/// One weekly departure of an airline's rotations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeeklyLeg {
    /// The month's route index (turn pipeline order).
    pub route_index: usize,
    /// Segment of the route, in round-trip order.
    pub segment: usize,
    /// Airport the leg leaves.
    pub from: AirportId,
    /// Airport the leg reaches.
    pub to: AirportId,
    /// Leg distance. Unit: km.
    pub km: u32,
    /// Departure. Unit: minutes from Monday 00:00 UTC, `0..10080`.
    pub departure_minute: u16,
    /// Block time. Unit: minutes.
    pub block_minutes: u16,
}

/// A connection between two route segments of one airline at a hub.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Link {
    /// Inbound leg: (route index, segment).
    pub first: (usize, usize),
    /// Outbound leg: (route index, segment).
    pub second: (usize, usize),
    /// Where passengers leave the first leg.
    pub origin: AirportId,
    /// The hub.
    pub hub: AirportId,
    /// Where passengers leave the second leg.
    pub destination: AirportId,
    /// Flown distance of both legs. Unit: km.
    pub flown_km: u32,
    /// Inbound flights a week with an onward flight in the window.
    pub weekly_connections: u32,
    /// Mean wait at the hub of those connections. Unit: minutes.
    pub average_wait_minutes: f64,
}

/// The weekly departures of one route segment.
struct SegmentTimes {
    from: AirportId,
    to: AirportId,
    km: u32,
    departures: Vec<i32>,
    arrivals: Vec<i32>,
}

/// Finds every link between one airline's weekly legs at its hubs.
///
/// # Arguments
/// * `legs` - The airline's weekly legs (any order).
/// * `is_hub` - Whether passengers may connect at an airport.
/// * `accept` - Called with the inbound and outbound leg's origin, hub,
///   destination and flown km before the timing is checked; returning
///   `false` drops the pair (no market, too long a detour, ...).
/// * `rules` - Connection window.
///
/// # Returns
/// Links in (inbound, outbound) segment order. Two legs of the same route never link.
pub fn find_links(
    legs: &[WeeklyLeg],
    is_hub: impl Fn(AirportId) -> bool,
    mut accept: impl FnMut(AirportId, AirportId, AirportId, u32) -> bool,
    rules: &HubRules,
) -> Vec<Link> {
    let mut groups: BTreeMap<(usize, usize), SegmentTimes> = BTreeMap::new();
    for leg in legs {
        let g = groups
            .entry((leg.route_index, leg.segment))
            .or_insert_with(|| SegmentTimes {
                from: leg.from,
                to: leg.to,
                km: leg.km,
                departures: Vec::new(),
                arrivals: Vec::new(),
            });
        let departure = i32::from(leg.departure_minute);
        g.departures.push(departure);
        g.arrivals
            .push((departure + i32::from(leg.block_minutes)).rem_euclid(WEEK_MINUTES));
    }
    let (min_wait, max_wait) = (
        i32::from(rules.min_connection_minutes),
        i32::from(rules.max_connection_minutes),
    );
    let mut links = Vec::new();
    for (&inbound, a) in &groups {
        if !is_hub(a.to) {
            continue;
        }
        for (&outbound, b) in &groups {
            if outbound.0 == inbound.0 || b.from != a.to || b.to == a.from {
                continue;
            }
            let flown_km = a.km + b.km;
            if !accept(a.from, a.to, b.to, flown_km) {
                continue;
            }
            let mut count = 0u32;
            let mut waits = 0i64;
            for &arrival in &a.arrivals {
                let best = b
                    .departures
                    .iter()
                    .map(|&d| (d - arrival).rem_euclid(WEEK_MINUTES))
                    .filter(|w| (min_wait..=max_wait).contains(w))
                    .min();
                if let Some(wait) = best {
                    count += 1;
                    waits += i64::from(wait);
                }
            }
            if count == 0 {
                continue;
            }
            let average_wait_minutes = waits as f64 / f64::from(count);
            links.push(Link {
                first: inbound,
                second: outbound,
                origin: a.from,
                hub: a.to,
                destination: b.to,
                flown_km,
                weekly_connections: count.min(b.departures.len() as u32),
                average_wait_minutes,
            });
        }
    }
    links
}

/// One hub of the viewing airline on the hub screen.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct HubRow {
    /// The airport.
    pub airport: AirportId,
    /// Its IATA code.
    pub code: String,
    /// Its city.
    pub city: String,
    /// Whether it is the home base (always a hub, no extra cost).
    pub is_home_base: bool,
    /// How its departures are timed (rolling for airports that are not hubs).
    pub schedule: HubSchedule,
    /// The airline's departures a week by local hour (index 0 = 00:00-00:59),
    /// as they are planned now; empty for airports that are not hubs.
    pub departures_by_hour: Vec<u32>,
    /// Open routes of the airline that stop there.
    pub routes: u32,
    /// Passengers who connected there last month.
    pub connecting_passengers: u32,
    /// Itineraries through it that carried passengers last month.
    pub itineraries: u32,
    /// Ticket revenue of those itineraries last month. Unit: cents.
    pub revenue_cents: i64,
}

/// One itinerary through a hub, for the busiest list.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ItineraryRow {
    /// IATA codes of origin, hub and destination.
    pub codes: [String; 3],
    /// Connections a week.
    pub weekly_connections: u32,
    /// Mean wait at the hub. Unit: minutes.
    pub average_wait_minutes: u32,
    /// Passengers who wanted it.
    pub demand: u32,
    /// Passengers flown.
    pub passengers: u32,
    /// Ticket revenue. Unit: cents.
    pub revenue_cents: i64,
}

/// Everything the hub screen shows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct HubOverview {
    /// Most hubs besides the home base.
    pub max_extra_hubs: u8,
    /// Monthly cost of each hub besides the home base. Unit: cents.
    pub monthly_cost_cents: i64,
    /// Connection window. Unit: minutes.
    pub connection_minutes: [u16; 2],
    /// The home base first, then the named hubs in the order named.
    pub hubs: Vec<HubRow>,
    /// Airports the airline serves that are not hubs, most routes first.
    pub candidates: Vec<HubRow>,
    /// Last month's busiest itineraries, most passengers first (at most 25).
    pub top_itineraries: Vec<ItineraryRow>,
}

/// Planned weekly departures at each of an airline's hubs by local hour of the day.
fn departures_by_hour(
    world: &crate::world::World,
    data: &crate::game_data::GameData,
    airline: &crate::world::Airline,
) -> BTreeMap<AirportId, Vec<u32>> {
    let mut hours: BTreeMap<AirportId, Vec<u32>> = std::iter::once(airline.home_base)
        .chain(airline.hubs.iter().copied())
        .map(|hub| (hub, vec![0; 24]))
        .collect();
    for (_, legs) in current_rotations(world, data, airline.id) {
        for leg in legs {
            let segment = usize::from(leg.segment);
            let Some(route) = world.route(leg.route).filter(|r| segment < r.segment_count()) else {
                continue;
            };
            let (from, _) = route.segment_airports(segment);
            if let Some(counts) = hours.get_mut(&from) {
                let local = i32::from(leg.departure_minute) + utc_offset_minutes(data.airport(from));
                counts[(local.rem_euclid(MINUTES_PER_DAY) / 60) as usize] += 1;
            }
        }
    }
    hours
}

/// The hub screen for one airline.
///
/// # Arguments
/// * `world` - Normally the session preview, so queued hub changes show.
/// * `last` - Last month's report, if a month was played.
pub fn hub_overview(
    world: &crate::world::World,
    data: &crate::game_data::GameData,
    viewer: crate::ids::AirlineId,
    last: Option<&crate::report::TurnReport>,
) -> HubOverview {
    let rules = &data.rules.hubs;
    let Some(airline) = world.airline(viewer) else {
        return HubOverview {
            max_extra_hubs: rules.max_extra_hubs,
            monthly_cost_cents: rules.monthly_cost_cents,
            connection_minutes: [rules.min_connection_minutes, rules.max_connection_minutes],
            hubs: Vec::new(),
            candidates: Vec::new(),
            top_itineraries: Vec::new(),
        };
    };
    let mine: Vec<&crate::report::ConnectionReport> = last
        .map(|r| r.connections.iter().filter(|c| c.airline == viewer).collect())
        .unwrap_or_default();
    let mut route_count: BTreeMap<AirportId, u32> = BTreeMap::new();
    for route in world.open_routes(viewer) {
        for &stop in &route.stops {
            *route_count.entry(stop).or_default() += 1;
        }
    }
    let departures = departures_by_hour(world, data, airline);
    let row = |airport: AirportId| {
        let a = data.airport(airport);
        let through: Vec<_> = mine.iter().filter(|c| c.hub == airport).collect();
        HubRow {
            airport,
            code: a.iata_code.clone(),
            city: data.airport_city[airport.index()]
                .map_or_else(|| a.municipality.clone(), |c| data.city(c).name.clone()),
            is_home_base: airline.home_base == airport,
            schedule: airline.hub_schedule_at(airport),
            departures_by_hour: departures.get(&airport).cloned().unwrap_or_default(),
            routes: route_count.get(&airport).copied().unwrap_or(0),
            connecting_passengers: through.iter().map(|c| c.passengers).sum(),
            itineraries: through.len() as u32,
            revenue_cents: through.iter().map(|c| c.revenue_cents).sum(),
        }
    };
    let hubs: Vec<HubRow> = std::iter::once(airline.home_base)
        .chain(airline.hubs.iter().copied())
        .map(row)
        .collect();
    let mut candidates: Vec<HubRow> = route_count
        .keys()
        .copied()
        .filter(|&a| !airline.is_hub(a))
        .map(row)
        .collect();
    candidates.sort_by_key(|r| (std::cmp::Reverse(r.routes), r.airport));
    let mut top: Vec<_> = mine.clone();
    top.sort_by_key(|c| (std::cmp::Reverse(c.passengers), c.first_route, c.second_route));
    let code = |a: AirportId| data.airport(a).iata_code.clone();
    let top_itineraries = top
        .into_iter()
        .take(25)
        .map(|c| ItineraryRow {
            codes: [code(c.origin), code(c.hub), code(c.destination)],
            weekly_connections: c.weekly_connections,
            average_wait_minutes: c.average_wait_minutes,
            demand: c.demand,
            passengers: c.passengers,
            revenue_cents: c.revenue_cents,
        })
        .collect();
    HubOverview {
        max_extra_hubs: rules.max_extra_hubs,
        monthly_cost_cents: rules.monthly_cost_cents,
        connection_minutes: [rules.min_connection_minutes, rules.max_connection_minutes],
        hubs,
        candidates,
        top_itineraries,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::tests::hub_rules;

    fn leg(route_index: usize, from: u32, to: u32, departure_minute: u16) -> WeeklyLeg {
        WeeklyLeg {
            route_index,
            segment: 0,
            from: AirportId(from),
            to: AirportId(to),
            km: 1000,
            departure_minute,
            block_minutes: 120,
        }
    }

    fn links(legs: &[WeeklyLeg]) -> Vec<Link> {
        find_links(legs, |a| a == AirportId(1), |_, _, _, _| true, &hub_rules())
    }

    #[test]
    fn flights_inside_the_window_connect() {
        // Arrives at the hub at 10:00; onward flights at 10:30 (too soon) and 12:00.
        let found = links(&[leg(0, 0, 1, 480), leg(1, 1, 2, 630), leg(1, 1, 2, 720)]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].weekly_connections, 1);
        assert!((found[0].average_wait_minutes - 120.0).abs() < 1e-9);
        assert_eq!((found[0].origin, found[0].destination), (AirportId(0), AirportId(2)));
    }

    #[test]
    fn no_links_outside_hubs_within_a_route_or_back_home() {
        // Hub 1 only; a route never links with itself; A-H-A is not a trip.
        assert!(links(&[leg(0, 0, 2, 480), leg(1, 2, 3, 720)]).is_empty());
        let same_route = [
            leg(0, 0, 1, 480),
            WeeklyLeg {
                segment: 1,
                ..leg(0, 1, 2, 720)
            },
        ];
        assert!(links(&same_route).is_empty());
        assert!(links(&[leg(0, 0, 1, 480), leg(1, 1, 0, 720)]).is_empty());
    }

    #[test]
    fn connections_wrap_around_the_week() {
        // Sunday 23:00 arrival (departure 21:00), Monday 01:00 departure.
        let found = links(&[leg(0, 0, 1, 10080 - 180), leg(1, 1, 2, 60)]);
        assert_eq!(found.len(), 1);
        assert!((found[0].average_wait_minutes - 120.0).abs() < 1e-9);
    }

    #[test]
    fn a_link_counts_no_more_connections_than_onward_flights() {
        let found = links(&[leg(0, 0, 1, 480), leg(0, 0, 1, 500), leg(1, 1, 2, 720)]);
        assert_eq!(found[0].weekly_connections, 1);
    }
}
