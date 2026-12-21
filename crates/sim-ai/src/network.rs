//! Network helpers shared by founding and the monthly planner: which
//! airports an AI airline could fly to from its hub, and how many weekly
//! round trips a route should get.

use std::collections::{BTreeMap, BTreeSet};

use sim_core::cabin::{AircraftConfig, total_seats};
use sim_core::command::config_range_km;
use sim_core::demand::{DemandConditions, SegmentDemand, growth_factor, monthly_demand};
use sim_core::economics::round_trips_per_week;
use sim_core::game_data::GameData;
use sim_core::geo::great_circle_km;
use sim_core::ids::{AirlineId, AirportId, CityId};
use sim_core::world::World;

use crate::profile::AiProfile;

/// A market is too thin for a route when it fills less than this share of
/// the profile's fewest weekly round trips at the target load factor.
const THIN_MARKET_SHARE: f64 = 0.5;

/// Average weeks in a month.
const WEEKS_PER_MONTH: f64 = 365.0 / 12.0 / 7.0;

/// A possible nonstop route from the hub.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Destination {
    /// The airport flown to.
    pub airport: AirportId,
    /// Great-circle distance from the hub, rounded. Unit: km.
    pub distance_km: u32,
    /// Passengers per month in both directions at suggested fares, all
    /// carriers and the outside option together.
    pub market_demand: f64,
}

/// Total market demand between two cities, both directions, at the
/// reference fare and this month's conditions. Unit: passengers per month.
///
/// # Determinism
/// Uses `libm` through [`monthly_demand`]; no RNG.
pub fn pair_demand(world: &World, data: &GameData, a: CityId, b: CityId) -> f64 {
    let conditions = DemandConditions {
        month_index: world.date.month_index(),
        business_index: world.economy.business_index,
        growth: growth_factor(world.date.year, world.settings.demand_growth_per_year),
        curves: &data.season_curves,
        business_curve: data.business_curve,
    };
    let reference = SegmentDemand {
        business: 1.0,
        leisure: 1.0,
    };
    [(a, b), (b, a)]
        .into_iter()
        .filter_map(|(from, to)| data.market_id(from, to))
        .map(|id| {
            let m = data.market(id);
            monthly_demand(
                m,
                data.city(m.origin),
                data.city(m.destination),
                reference,
                &conditions,
                &data.rules,
            )
            .total()
        })
        .sum()
}

/// Airports the airline could fly to nonstop from `hub`, busiest market first.
///
/// One airport per city: the busiest one in the world ranking. Leaves out
/// the hub's own city, cities the airline already flies to from the hub,
/// airports ranked below the profile's `destination_rank_max`, and
/// distances outside its `route_km`.
///
/// # Determinism
/// Sorted by demand, then airport ID.
pub fn destinations(
    world: &World,
    data: &GameData,
    airline: AirlineId,
    hub: AirportId,
    p: &AiProfile,
) -> Vec<Destination> {
    let Some(hub_city) = data.airport_city[hub.index()] else {
        return Vec::new();
    };
    let hub_position = data.airport(hub).position;
    let rank = |a: AirportId| data.airport_importance[a.index()].rank;
    let mut served: BTreeSet<CityId> = world
        .routes_at(airline, hub)
        .flat_map(|r| r.stop_cities.iter().copied())
        .collect();
    served.insert(hub_city);
    // The busiest eligible airport of each city.
    let mut best: BTreeMap<CityId, AirportId> = BTreeMap::new();
    for a in &data.airports {
        let Some(city) = data.airport_city[a.id.index()] else {
            continue;
        };
        if served.contains(&city) || rank(a.id) > p.destination_rank_max {
            continue;
        }
        let entry = best.entry(city).or_insert(a.id);
        if (rank(a.id), a.id) < (rank(*entry), *entry) {
            *entry = a.id;
        }
    }
    let mut found: Vec<Destination> = best
        .into_iter()
        .filter_map(|(city, airport)| {
            let distance_km = great_circle_km(hub_position, data.airport(airport).position).round() as u32;
            if distance_km < p.route_km[0] || distance_km > p.route_km[1] {
                return None;
            }
            Some(Destination {
                airport,
                distance_km,
                market_demand: pair_demand(world, data, hub_city, city),
            })
        })
        .collect();
    found.sort_by(|x, y| {
        y.market_demand
            .total_cmp(&x.market_demand)
            .then(x.airport.cmp(&y.airport))
    });
    found
}

/// A configuration and frequency for a new route.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoutePlan {
    /// The configuration that flies it.
    pub config: AircraftConfig,
    /// Weekly round trips.
    pub weekly_round_trips: u16,
    /// Aircraft the round trips take: round trips over what one aircraft
    /// flies per week.
    pub aircraft_needed: f64,
}

/// Sizes a route to a destination with the airline's configurations.
///
/// Expects the profile's `capture_share` of the market and sizes the
/// frequency for its target load factor. Picks the smallest configuration
/// in range that fits the demand within the profile's most weekly round
/// trips, else the largest in range.
///
/// # Arguments
/// * `configs` - Configurations to choose from, with the aircraft each has
///   free; a configuration with too few free aircraft is skipped.
///
/// # Returns
/// `None` when no configuration has the range, the market is too thin for
/// the profile's fewest weekly round trips, or too few aircraft are free.
pub fn size_route(
    data: &GameData,
    destination: &Destination,
    configs: &[(AircraftConfig, f64)],
    p: &AiProfile,
) -> Option<RoutePlan> {
    let mut in_range: Vec<(AircraftConfig, f64, u32)> = configs
        .iter()
        .filter(|(c, _)| config_range_km(c, data) >= destination.distance_km)
        .map(|&(c, free)| (c, free, total_seats(data.aircraft_type(c.aircraft_type), &c.cabin)))
        .filter(|&(_, _, seats)| seats > 0)
        .collect();
    in_range.sort_by_key(|&(c, _, seats)| (seats, c.aircraft_type));
    let one_way_passengers = destination.market_demand * p.capture_share / 2.0;
    let target_lf = f64::from(p.target_load_factor_bp) / 10000.0;
    let [fewest, most] = p.weekly_round_trips;
    let trips_for = |seats: u32| one_way_passengers / (f64::from(seats) * target_lf * WEEKS_PER_MONTH);
    let chosen = in_range
        .iter()
        .find(|&&(_, _, seats)| trips_for(seats) <= f64::from(most))
        .or(in_range.last())?;
    let (config, free, seats) = *chosen;
    let wanted = trips_for(seats);
    if wanted < f64::from(fewest) * THIN_MARKET_SHARE {
        return None;
    }
    let per_aircraft = round_trips_per_week(
        data.aircraft_type(config.aircraft_type),
        destination.distance_km,
        &data.rules,
    );
    if per_aircraft == 0 {
        return None;
    }
    let mut trips = (wanted.round() as u16).clamp(fewest, most);
    while f64::from(trips) / f64::from(per_aircraft) > free {
        if trips <= fewest {
            return None;
        }
        trips -= 1;
    }
    Some(RoutePlan {
        config,
        weekly_round_trips: trips,
        aircraft_needed: f64::from(trips) / f64::from(per_aircraft),
    })
}
