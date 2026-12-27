//! Traffic views for the map: busy airports, city-pair supply and demand,
//! and the week's scheduled flights.
//!
//! Three read-only queries on the preview world, one for each thing the map
//! can show besides the route network of [`crate::view`]:
//!
//! * [`airport_traffic`] rates every airport by its flights and its demand;
//! * [`airport_links`] sets the demand between one airport's city and every
//!   other city against the direct seats flown;
//! * [`flight_schedule`] lists every flight of the week with its path, so
//!   that the UI can place aircraft on the map at any minute.
//!
//! All figures come from schedules and expectations: no delays, no
//! cancellations and no random numbers. The level bounds are in
//! `[map.traffic]` in `rules.toml`; they only colour the map and are not
//! gameplay rules.
//!
//! Timetables and the totals of all airlines are public, like any airport's
//! departure board. Another airline's aircraft types need market intelligence
//! (see [`crate::intel`]).

use std::collections::BTreeMap;

use serde::Serialize;

use crate::cabin::total_seats;
use crate::demand::{SegmentDemand, current_conditions, monthly_demand};
use crate::game_data::GameData;
use crate::geo::{WEB_MERCATOR_MAX_LAT_DEG, great_circle_arc, great_circle_km, split_at_latitude_limit};
use crate::ids::{AircraftId, AirlineId, AirportId, CityId, RouteId};
use crate::intel::has_intel;
use crate::query::current_rotations;
use crate::schedule::segment_block_minutes;
use crate::slots::airline_movements;
use crate::world::World;

/// Average weeks in a month: 365 days / 12 months / 7 days.
const WEEKS_PER_MONTH: f64 = 365.0 / 84.0;

/// Flights and demand of one airport.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AirportTraffic {
    /// The airport.
    pub airport: AirportId,
    /// All airlines' weekly take-offs and landings.
    pub weekly_movements: u32,
    /// The viewer's weekly take-offs and landings.
    pub own_weekly_movements: u32,
    /// Expected demand this month from and to the airport's city, all
    /// markets, all carriers. Airports of one city share this figure.
    /// Unit: passengers per month.
    pub city_monthly_demand: u32,
    /// The airport's estimated part of `city_monthly_demand`, split between
    /// the city's airports by their traffic score so that a small airport
    /// next to a big one does not look as strong. For the map only:
    /// passengers may use any airport of their city. Same unit.
    pub estimated_monthly_demand: u32,
    /// How busy the airport is: how many of
    /// [`AirportTrafficMap::busy_bounds`] its movements reach.
    pub busy_level: u8,
    /// How strong the demand is: how many of
    /// [`AirportTrafficMap::demand_bounds`] its estimated demand reaches.
    pub demand_level: u8,
}

/// Every airport's traffic, with the bounds of the levels for the legend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AirportTrafficMap {
    /// Airports that serve a city, in ID order.
    pub airports: Vec<AirportTraffic>,
    /// Lowest weekly movements of each busy level from 1 up, ascending.
    pub busy_bounds: Vec<u32>,
    /// Lowest monthly demand of each demand level from 1 up, ascending.
    pub demand_bounds: Vec<u32>,
}

/// How the direct seats between two cities compare with the demand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum LinkSupply {
    /// Nobody flies between the cities.
    Unserved,
    /// Seats are below `[map.traffic] short_supply_below_bp` of the demand.
    Short,
    /// Seats and demand are close.
    Balanced,
    /// Seats are above `[map.traffic] ample_supply_above_bp` of the demand.
    Ample,
}

/// Supply and demand between the selected airport's city and another city.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AirportLink {
    /// The other city's airport the link is drawn to: the one with the most
    /// seats from the selected airport, else the city's busiest airport.
    pub airport: AirportId,
    /// The other city.
    pub city: CityId,
    /// Its name.
    pub city_name: String,
    /// Airport-to-airport distance. Unit: km.
    pub distance_km: u32,
    /// Expected demand this month between the two cities, both directions,
    /// all carriers, at the suggested fare. Unit: passengers per month.
    pub monthly_demand: u32,
    /// Share of that demand that is business travel. Unit: basis points.
    pub business_share_bp: u32,
    /// Seats flown between the two cities, from any of their airports, both
    /// directions, all carriers. Unit: seats per month.
    pub monthly_seats: u32,
    /// The viewer's part of `monthly_seats`.
    pub own_monthly_seats: u32,
    /// Flights between the selected airport and the other city, both
    /// directions, all carriers.
    pub weekly_flights: u32,
    /// The viewer's part of `weekly_flights`.
    pub own_weekly_flights: u32,
    /// `monthly_seats` over `monthly_demand`. Unit: basis points.
    pub coverage_bp: u32,
    /// `coverage_bp` as a class.
    pub supply: LinkSupply,
    /// How strong the demand is: how many of
    /// [`AirportLinks::demand_bounds`] it reaches.
    pub demand_level: u8,
    /// Great-circle arc within Web Mercator's latitudes, as in
    /// [`RouteArc::path_parts`](crate::view::RouteArc::path_parts).
    pub path_parts: Vec<Vec<[f64; 2]>>,
    /// Arc parts over a polar cap, as in
    /// [`RouteArc::polar_parts`](crate::view::RouteArc::polar_parts).
    pub polar_parts: Vec<Vec<[f64; 2]>>,
}

/// Supply and demand between one airport and the cities it matters to.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AirportLinks {
    /// The selected airport.
    pub airport: AirportId,
    /// The biggest markets (at most `[map.traffic] max_links`) and every
    /// other city with a flight from the airport, most demand first.
    pub links: Vec<AirportLink>,
    /// Lowest monthly demand of each link demand level from 1 up, ascending.
    pub demand_bounds: Vec<u32>,
}

/// The great-circle path between two airports, shared by flights both ways.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FlightPath {
    /// The airport with the lower ID.
    pub from: AirportId,
    /// The airport with the higher ID.
    pub to: AirportId,
    /// Distance. Unit: km.
    pub distance_km: u32,
    /// Points evenly spaced along the arc from `from` to `to`, as
    /// `[lon_deg, lat_deg]` with longitudes unwrapped across the antimeridian.
    pub points: Vec<[f64; 2]>,
}

/// One scheduled flight of the week.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ScheduledFlight {
    /// Operating airline.
    pub airline: AirlineId,
    /// The aircraft.
    pub aircraft: AircraftId,
    /// Route flown.
    pub route: RouteId,
    /// Index into [`FlightSchedule::paths`].
    pub path: u32,
    /// Whether the flight goes from the path's `to` back to its `from`.
    pub is_reversed: bool,
    /// Leaves the gate. Unit: minutes from Monday 00:00 UTC, `0..10080`.
    pub departure_minute: u32,
    /// Takes off, half the taxi time after departure. Same unit; may pass
    /// the end of the week, like the two times below.
    pub takeoff_minute: u32,
    /// Lands, half the taxi time before arrival.
    pub landing_minute: u32,
    /// Reaches the gate.
    pub arrival_minute: u32,
    /// Type code of the aircraft; `None` for another airline's flight
    /// without market intelligence.
    pub aircraft_type_code: Option<String>,
    /// Seats on board; `None` like `aircraft_type_code`.
    pub seats: Option<u32>,
}

/// Every scheduled flight of one week; the week repeats.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FlightSchedule {
    /// Flights in departure order.
    pub flights: Vec<ScheduledFlight>,
    /// Paths the flights follow.
    pub paths: Vec<FlightPath>,
}

/// Number of ascending `bounds` that `value` reaches.
fn level(value: u32, bounds: &[u32]) -> u8 {
    bounds.iter().filter(|&&b| value >= b).count() as u8
}

/// Seats and flights between two places, all carriers and the viewer's.
#[derive(Default, Clone, Copy)]
struct Supply {
    weekly_seats: u64,
    own_weekly_seats: u64,
    weekly_flights: u32,
    own_weekly_flights: u32,
}

impl Supply {
    fn add(&mut self, seats: u64, flights: u32, is_own: bool) {
        self.weekly_seats += seats;
        self.weekly_flights += flights;
        if is_own {
            self.own_weekly_seats += seats;
            self.own_weekly_flights += flights;
        }
    }
}

/// Rates every airport that serves a city by flights and demand.
///
/// # Arguments
/// * `world` - The preview world (queued commands applied).
/// * `viewer` - The player's airline.
///
/// # Determinism
/// Demand uses `libm` through [`monthly_demand`]; sums in market order; no RNG.
pub fn airport_traffic(world: &World, data: &GameData, viewer: AirlineId) -> AirportTrafficMap {
    let rules = &data.rules.map.traffic;
    let conditions = current_conditions(world, data);
    let mut city_demand = vec![0.0_f64; data.cities.len()];
    for m in &data.markets {
        let demand = monthly_demand(
            m,
            data.city(m.origin),
            data.city(m.destination),
            AT_REFERENCE_FARE,
            &conditions,
            &data.rules,
        )
        .total();
        city_demand[m.origin.index()] += demand;
        city_demand[m.destination.index()] += demand;
    }
    let mut movements = vec![(0_u32, 0_u32); data.airports.len()];
    for airline in world.airlines.iter().filter(|a| !a.dissolved) {
        for (airport, count) in airline_movements(world, airline.id) {
            let (all, own) = &mut movements[airport.index()];
            *all += count;
            if airline.id == viewer {
                *own += count;
            }
        }
    }
    let score = |airport: AirportId| data.airport_importance[airport.index()].traffic_score;
    let airports = data
        .airports
        .iter()
        .filter_map(|a| {
            let city = data.airport_city[a.id.index()]?;
            let (weekly_movements, own_weekly_movements) = movements[a.id.index()];
            let demand = city_demand[city.index()];
            let city_score: f64 = data.city(city).airports.iter().map(|&x| score(x)).sum();
            let share = if city_score > 0.0 {
                score(a.id) / city_score
            } else {
                1.0
            };
            let estimated_monthly_demand = (demand * share).round() as u32;
            Some(AirportTraffic {
                airport: a.id,
                weekly_movements,
                own_weekly_movements,
                city_monthly_demand: demand.round() as u32,
                estimated_monthly_demand,
                busy_level: level(weekly_movements, &rules.busy_weekly_movements),
                demand_level: level(estimated_monthly_demand, &rules.airport_monthly_demand),
            })
        })
        .collect();
    AirportTrafficMap {
        airports,
        busy_bounds: rules.busy_weekly_movements.clone(),
        demand_bounds: rules.airport_monthly_demand.clone(),
    }
}

/// Fare ratio of a market priced at the reference fare.
const AT_REFERENCE_FARE: SegmentDemand = SegmentDemand {
    business: 1.0,
    leisure: 1.0,
};

/// Sets the demand between one airport's city and other cities against the
/// seats flown between them.
///
/// Seats count every pair of stops of a route, so a flight A-B-C supplies
/// A-B, B-C and A-C with all its seats, as in the market model. Seats that
/// connecting passengers take are not deducted.
///
/// # Arguments
/// * `world` - The preview world (queued commands applied).
/// * `viewer` - The player's airline.
/// * `airport` - The selected airport.
///
/// # Returns
/// `None` if the airport does not exist; no links if it serves no city.
///
/// # Determinism
/// Demand uses `libm` through [`monthly_demand`]; no RNG.
pub fn airport_links(world: &World, data: &GameData, viewer: AirlineId, airport: AirportId) -> Option<AirportLinks> {
    let selected = data.airports.get(airport.index())?;
    let rules = &data.rules.map.traffic;
    let mut result = AirportLinks {
        airport,
        links: Vec::new(),
        demand_bounds: rules.link_monthly_demand.clone(),
    };
    let Some(city) = data.airport_city[airport.index()] else {
        return Some(result);
    };

    // Supply by other city (any airport pair), and from this airport by other airport.
    let mut by_city: BTreeMap<CityId, Supply> = BTreeMap::new();
    let mut by_airport: BTreeMap<CityId, BTreeMap<AirportId, Supply>> = BTreeMap::new();
    for route in world.routes.iter().filter(|r| r.is_open) {
        let Some(here) = route.stop_cities.iter().position(|&c| c == city) else {
            continue;
        };
        let is_own = route.airline == viewer;
        // One round trip flies each pair of stops once in each direction.
        let flights = 2 * route.weekly_round_trips();
        let seats: u64 = route
            .assignments
            .iter()
            .map(|a| {
                let t = data.aircraft_type(a.config.aircraft_type);
                2 * u64::from(a.weekly_round_trips) * u64::from(total_seats(t, &a.config.cabin))
            })
            .sum();
        for (stop, &other) in route.stop_cities.iter().enumerate().filter(|&(i, _)| i != here) {
            by_city.entry(other).or_default().add(seats, flights, is_own);
            if route.stops[here] == airport {
                by_airport
                    .entry(other)
                    .or_default()
                    .entry(route.stops[stop])
                    .or_default()
                    .add(seats, flights, is_own);
            }
        }
    }

    let conditions = current_conditions(world, data);
    let demand = |origin: CityId, destination: CityId| {
        data.market_id(origin, destination)
            .map_or_else(SegmentDemand::default, |id| {
                let m = data.market(id);
                monthly_demand(
                    m,
                    data.city(origin),
                    data.city(destination),
                    AT_REFERENCE_FARE,
                    &conditions,
                    &data.rules,
                )
            })
    };
    // Markets are sorted by origin; take this city's outbound range.
    let start = data.markets.partition_point(|m| m.origin < city);
    let end = data.markets.partition_point(|m| m.origin <= city);
    let mut others: Vec<(CityId, SegmentDemand)> = data.markets[start..end]
        .iter()
        .map(|m| {
            let (out, back) = (demand(city, m.destination), demand(m.destination, city));
            let both = SegmentDemand {
                business: out.business + back.business,
                leisure: out.leisure + back.leisure,
            };
            (m.destination, both)
        })
        .collect();
    others.sort_by(|a, b| b.1.total().total_cmp(&a.1.total()).then(a.0.cmp(&b.0)));

    for (rank, (other, both)) in others.into_iter().enumerate() {
        let flown = by_airport.get(&other);
        if rank >= rules.max_links && flown.is_none() {
            continue;
        }
        // The best served airport of the city, the first one on a tie.
        let served = flown.and_then(|airports| {
            airports
                .iter()
                .min_by_key(|(_, s)| std::cmp::Reverse(s.weekly_seats))
                .map(|(&id, _)| id)
        });
        let busiest = data
            .city(other)
            .airports
            .iter()
            .copied()
            .min_by_key(|a| data.airport_importance[a.index()].rank);
        let Some(target) = served.or(busiest) else {
            continue;
        };
        let supply = by_city.get(&other).copied().unwrap_or_default();
        let from_here = flown.map_or_else(Supply::default, |airports| {
            airports.values().fold(Supply::default(), |mut sum, s| {
                sum.weekly_flights += s.weekly_flights;
                sum.own_weekly_flights += s.own_weekly_flights;
                sum
            })
        });
        let per_month = |weekly: u64| (weekly as f64 * WEEKS_PER_MONTH).round() as u32;
        let total = both.total();
        let monthly = total.round() as u32;
        let monthly_seats = per_month(supply.weekly_seats);
        let coverage_bp = if total > 0.0 {
            (f64::from(monthly_seats) / total * 10000.0).round() as u32
        } else {
            0
        };
        let position = data.airport(target).position;
        let arc = great_circle_arc(selected.position, position, data.rules.map.arc_step_km);
        let split = split_at_latitude_limit(&arc, WEB_MERCATOR_MAX_LAT_DEG);
        result.links.push(AirportLink {
            airport: target,
            city: other,
            city_name: data.city(other).name.clone(),
            distance_km: great_circle_km(selected.position, position).round() as u32,
            monthly_demand: monthly,
            business_share_bp: if total > 0.0 {
                (both.business / total * 10000.0).round() as u32
            } else {
                0
            },
            monthly_seats,
            own_monthly_seats: per_month(supply.own_weekly_seats),
            weekly_flights: from_here.weekly_flights,
            own_weekly_flights: from_here.own_weekly_flights,
            coverage_bp,
            supply: if monthly_seats == 0 {
                LinkSupply::Unserved
            } else if coverage_bp < rules.short_supply_below_bp {
                LinkSupply::Short
            } else if coverage_bp > rules.ample_supply_above_bp {
                LinkSupply::Ample
            } else {
                LinkSupply::Balanced
            },
            demand_level: level(monthly, &rules.link_monthly_demand),
            path_parts: split.inside,
            polar_parts: split.outside,
        });
    }
    Some(result)
}

/// Lists every flight of the week, as planned for this month.
///
/// # Arguments
/// * `world` - The preview world (queued commands applied).
/// * `viewer` - The player's airline.
/// * `with_rivals` - Whether to include the other airlines' flights.
///
/// # Returns
/// Flights by departure time, then aircraft, and the paths they share.
///
/// # Determinism
/// Uses the planner of [`crate::schedule`] and `libm`; no RNG.
pub fn flight_schedule(world: &World, data: &GameData, viewer: AirlineId, with_rivals: bool) -> FlightSchedule {
    let intel = has_intel(world, data, viewer);
    let taxi = data.rules.ops.taxi_minutes;
    let mut path_index: BTreeMap<(AirportId, AirportId), u32> = BTreeMap::new();
    let mut paths = Vec::new();
    let mut flights = Vec::new();
    for airline in world.airlines.iter().filter(|a| !a.dissolved && !a.bankrupt) {
        let is_own = airline.id == viewer;
        if !is_own && !with_rivals {
            continue;
        }
        for (id, rotation) in current_rotations(world, data, airline.id) {
            let aircraft = &world.aircraft[id.index()];
            let aircraft_type = data.aircraft_type(aircraft.aircraft_type);
            let is_visible = is_own || intel;
            for leg in rotation {
                let segment = usize::from(leg.segment);
                let Some(route) = world.route(leg.route).filter(|r| segment < r.segment_count()) else {
                    continue;
                };
                let (from, to) = route.segment_airports(segment);
                let ends = (from.min(to), from.max(to));
                let path = *path_index.entry(ends).or_insert_with(|| {
                    let (a, b) = (data.airport(ends.0).position, data.airport(ends.1).position);
                    paths.push(FlightPath {
                        from: ends.0,
                        to: ends.1,
                        distance_km: great_circle_km(a, b).round() as u32,
                        points: great_circle_arc(a, b, data.rules.map.arc_step_km),
                    });
                    paths.len() as u32 - 1
                });
                let departure = u32::from(leg.departure_minute);
                let arrival = departure + segment_block_minutes(route, segment, aircraft_type, data);
                flights.push(ScheduledFlight {
                    airline: airline.id,
                    aircraft: id,
                    route: leg.route,
                    path,
                    is_reversed: from != ends.0,
                    departure_minute: departure,
                    takeoff_minute: departure + taxi / 2,
                    landing_minute: arrival - (taxi - taxi / 2),
                    arrival_minute: arrival,
                    aircraft_type_code: is_visible.then(|| aircraft_type.type_code.clone()),
                    seats: is_visible.then(|| total_seats(aircraft_type, &aircraft.cabin)),
                });
            }
        }
    }
    flights.sort_by_key(|f| (f.departure_minute, f.aircraft));
    FlightSchedule { flights, paths }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_counts_the_bounds_reached() {
        let bounds = [1, 50, 200];
        assert_eq!(level(0, &bounds), 0);
        assert_eq!(level(1, &bounds), 1);
        assert_eq!(level(199, &bounds), 2);
        assert_eq!(level(5000, &bounds), 3);
    }
}
