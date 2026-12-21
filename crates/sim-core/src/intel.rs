//! Market intelligence: the map's info mode and the competitor detail.
//!
//! The map's info mode shows everything the game keeps about an airport
//! ([`airport_detail`]) and a popup for a route ([`route_info`]); the
//! Competitors screen opens one airline's routes and fleet
//! ([`competitor_detail`]). These are read-only views built on the preview
//! world and the last report, like the views in [`crate::query`].
//!
//! Anything about another airline's network, fares, fleet or results is
//! market intelligence: the player sees it only while employing the VP named
//! by `[vp] intel_role` in `rules.toml` (M3 decision: competitor detail is a
//! VP feature). Totals that any traveller could count, such as all flights
//! at an airport, stay visible.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::calendar::GameDate;
use crate::demand::{SegmentDemand, current_conditions, monthly_demand};
use crate::game_data::GameData;
use crate::geo::great_circle_km;
use crate::ids::{AirlineId, AirportId, CityId, RouteId};
use crate::query::{
    AirportInfo, MarketCarrier, OwnershipView, RouteRow, airport_info, config_view, fleet, market_carriers,
    market_fares, route_class, route_list, route_month, route_row, scheduled_round_trips, stop_codes,
};
use crate::report::TurnReport;
use crate::slots::{airline_movements, is_coordinated};
use crate::vp::VpRole;
use crate::world::{Route, RouteClass, World};

/// Most destination markets listed for an airport.
pub const TOP_MARKETS: usize = 10;

/// Whether `viewer` employs the VP that unlocks market intelligence.
pub fn has_intel(world: &World, data: &GameData, viewer: AirlineId) -> bool {
    world
        .airline(viewer)
        .is_some_and(|a| a.vp(data.rules.vp.intel_role).is_some())
}

/// The city an airport serves, with the indices demand is built from.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CityStats {
    /// Display name.
    pub name: String,
    /// Region code from the city data.
    pub region: String,
    /// Population. Unit: thousands.
    pub population_thousands: u32,
    /// Income index (1.0 = world reference).
    pub income_index: f64,
    /// Business travel index (1.0 = world reference).
    pub business_index: f64,
    /// Tourism index (1.0 = world reference).
    pub tourism_index: f64,
    /// Key of the season curve its leisure demand follows, e.g. `north_warm`.
    pub season_curve: String,
    /// That curve's demand multiplier for each month, January first.
    pub leisure_season: Vec<f64>,
    /// The business season curve, the same for every city.
    pub business_season: Vec<f64>,
    /// Business-cycle index of the city's economic region (1.0 = neutral).
    pub region_economy_index: f64,
    /// IATA codes of every airport serving the city.
    pub airport_codes: Vec<String>,
}

/// One destination market of an airport's city.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CityMarket {
    /// The other city.
    pub city: CityId,
    /// Its name.
    pub city_name: String,
    /// IATA code of its busiest airport.
    pub airport_code: String,
    /// City-to-city distance. Unit: km.
    pub distance_km: u32,
    /// Expected demand this month, both directions, all carriers, at the
    /// suggested fare. Unit: passengers per month.
    pub monthly_demand: u32,
    /// Share of that demand that is business travel. Unit: basis points.
    pub business_share_bp: u32,
}

/// Slots at a coordinated airport.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AirportSlotStats {
    /// Weekly movements the airport can handle for game airlines.
    pub capacity: u32,
    /// Weekly movements held by all airlines.
    pub held: u32,
    /// Weekly movements nobody holds.
    pub pool: u32,
    /// Weekly movements the viewer holds.
    pub own_held: u32,
}

/// One of the viewer's routes through an airport.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AirportRoute {
    /// The route.
    pub route: RouteId,
    /// IATA codes of its stops in outbound order.
    pub stop_codes: Vec<String>,
    /// Round trips per week the airline wants to fly.
    pub weekly_round_trips: u32,
    /// Last month's load factor, if it flew. Unit: basis points.
    pub load_factor_bp: Option<u32>,
    /// Last month's profit, if it flew. Unit: cents.
    pub profit_cents: Option<i64>,
}

/// One airline's flights at an airport.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AirportAirline {
    /// The airline.
    pub airline: AirlineId,
    /// Its name.
    pub name: String,
    /// Whether it is the viewer.
    pub is_self: bool,
    /// Weekly take-offs and landings.
    pub weekly_movements: u32,
    /// Open routes through the airport.
    pub routes: u32,
    /// Whether the airport is one of its hubs.
    pub is_hub: bool,
}

/// Everything the map's info mode shows about an airport.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AirportDetail {
    /// The airport's list entry: names, position, size and traffic rank.
    pub airport: AirportInfo,
    /// ICAO code.
    pub icao_code: String,
    /// Elevation, if known. Unit: feet.
    pub elevation_ft: Option<i32>,
    /// Longest runway, if known. Unit: feet.
    pub longest_runway_ft: Option<u32>,
    /// Runways long enough for wide-bodies.
    pub long_runway_count: u32,
    /// Traffic score the rank is built from (demand index).
    pub traffic_score: f64,
    /// The city the airport serves, if any.
    pub city: Option<CityStats>,
    /// Expected demand this month from and to the city, all markets, all
    /// carriers. Unit: passengers per month.
    pub city_monthly_demand: u32,
    /// The city's biggest markets this month, at most [`TOP_MARKETS`].
    pub top_markets: Vec<CityMarket>,
    /// Slots, if the airport is coordinated.
    pub slots: Option<AirportSlotStats>,
    /// Whether it is the viewer's home base.
    pub is_home_base: bool,
    /// Whether it is one of the viewer's hubs.
    pub is_hub: bool,
    /// The viewer's weekly take-offs and landings.
    pub own_weekly_movements: u32,
    /// All airlines' weekly take-offs and landings.
    pub all_weekly_movements: u32,
    /// Airlines flying from the airport.
    pub airline_count: u32,
    /// The viewer's routes through the airport, in ID order.
    pub own_routes: Vec<AirportRoute>,
    /// Every airline flying from the airport, most movements first; `None`
    /// without market intelligence.
    pub airlines: Option<Vec<AirportAirline>>,
    /// The VP role that unlocks market intelligence.
    pub intel_role: VpRole,
}

/// Builds the info-mode view of one airport.
///
/// # Arguments
/// * `world` - The preview world (queued commands applied).
/// * `viewer` - The player's airline.
/// * `airport` - The airport.
/// * `last` - Last month's report, for route results.
///
/// Returns `None` if the airport does not exist.
///
/// # Determinism
/// Demand uses `libm` through [`monthly_demand`]; no RNG.
pub fn airport_detail(
    world: &World,
    data: &GameData,
    viewer: AirlineId,
    airport: AirportId,
    last: Option<&TurnReport>,
) -> Option<AirportDetail> {
    let a = data.airports.get(airport.index())?;
    let city = data.airport_city[airport.index()];
    let (city_monthly_demand, top_markets) = city.map_or((0, Vec::new()), |c| city_markets(world, data, c));
    let own_airline = world.airline(viewer);
    let mut airlines: Vec<AirportAirline> = world
        .airlines
        .iter()
        .filter(|x| !x.dissolved)
        .filter_map(|x| {
            let movements = airline_movements(world, x.id).get(&airport).copied().unwrap_or(0);
            let routes = world.open_routes(x.id).filter(|r| r.stops.contains(&airport)).count() as u32;
            (routes > 0).then(|| AirportAirline {
                airline: x.id,
                name: x.name.clone(),
                is_self: x.id == viewer,
                weekly_movements: movements,
                routes,
                is_hub: x.home_base == airport || x.hubs.contains(&airport),
            })
        })
        .collect();
    airlines.sort_by(|p, q| {
        q.weekly_movements
            .cmp(&p.weekly_movements)
            .then(p.airline.cmp(&q.airline))
    });
    let slots = (is_coordinated(data, airport) && !world.slots.is_off())
        .then(|| world.slots.airport(airport))
        .flatten()
        .map(|s| AirportSlotStats {
            capacity: s.capacity_weekly_movements,
            held: s.held(),
            pool: s.pool(),
            own_held: s.holding(viewer).map_or(0, |h| h.weekly_movements),
        });
    let own_routes = world
        .open_routes(viewer)
        .filter(|r| r.stops.contains(&airport))
        .map(|r| {
            let month = last.and_then(|rep| route_month(rep, r.id));
            AirportRoute {
                route: r.id,
                stop_codes: stop_codes(&r.stops, data),
                weekly_round_trips: r.weekly_round_trips(),
                load_factor_bp: month.map(|m| m.outlook.load_factor_bp),
                profit_cents: month.map(|m| m.outlook.profit_cents),
            }
        })
        .collect();
    Some(AirportDetail {
        airport: airport_info(data, a),
        icao_code: a.icao_code.clone(),
        elevation_ft: a.elevation_ft,
        longest_runway_ft: a.longest_runway_ft,
        long_runway_count: a.long_runway_count,
        traffic_score: data.airport_importance[airport.index()].traffic_score,
        city: city.map(|c| {
            let c = data.city(c);
            CityStats {
                name: c.name.clone(),
                region: c.region.clone(),
                population_thousands: c.population_thousands,
                income_index: c.income_index,
                business_index: c.business_index,
                tourism_index: c.tourism_index,
                season_curve: data.season_curves[c.season_curve].name.clone(),
                leisure_season: data.season_curves[c.season_curve].factors.to_vec(),
                business_season: data.season_curves[data.business_curve].factors.to_vec(),
                region_economy_index: world.economy.region_index(data.city_region[c.id.index()]),
                airport_codes: c.airports.iter().map(|&x| data.airport(x).iata_code.clone()).collect(),
            }
        }),
        city_monthly_demand,
        top_markets,
        slots,
        is_home_base: own_airline.is_some_and(|x| x.home_base == airport),
        is_hub: own_airline.is_some_and(|x| x.home_base == airport || x.hubs.contains(&airport)),
        own_weekly_movements: airlines.iter().find(|x| x.is_self).map_or(0, |x| x.weekly_movements),
        all_weekly_movements: airlines.iter().map(|x| x.weekly_movements).sum(),
        airline_count: airlines.len() as u32,
        own_routes,
        airlines: has_intel(world, data, viewer).then_some(airlines),
        intel_role: data.rules.vp.intel_role,
    })
}

/// Total expected demand of a city this month and its biggest markets.
fn city_markets(world: &World, data: &GameData, city: CityId) -> (u32, Vec<CityMarket>) {
    let conditions = current_conditions(world, data);
    let reference = SegmentDemand {
        business: 1.0,
        leisure: 1.0,
    };
    let demand = |origin: CityId, destination: CityId| {
        data.market_id(origin, destination).map(|id| {
            let m = data.market(id);
            monthly_demand(
                m,
                data.city(m.origin),
                data.city(m.destination),
                reference,
                &conditions,
                &data.rules,
            )
        })
    };
    // Markets are sorted by origin; take this city's outbound range.
    let start = data.markets.partition_point(|m| m.origin < city);
    let end = data.markets.partition_point(|m| m.origin <= city);
    let mut markets = Vec::new();
    let mut total = 0.0;
    for m in &data.markets[start..end] {
        let out = demand(city, m.destination);
        let back = demand(m.destination, city);
        let business = out.map_or(0.0, |d| d.business) + back.map_or(0.0, |d| d.business);
        let both = out.map_or(0.0, |d| d.total()) + back.map_or(0.0, |d| d.total());
        total += both;
        let other = data.city(m.destination);
        let airport_code = other
            .airports
            .iter()
            .min_by_key(|&&x| data.airport_importance[x.index()].rank)
            .map_or_else(String::new, |&x| data.airport(x).iata_code.clone());
        markets.push(CityMarket {
            city: other.id,
            city_name: other.name.clone(),
            airport_code,
            distance_km: m.distance_km.round() as u32,
            monthly_demand: both.round() as u32,
            business_share_bp: if both > 0.0 {
                (business / both * 10000.0).round() as u32
            } else {
                0
            },
        });
    }
    markets.sort_by(|a, b| b.monthly_demand.cmp(&a.monthly_demand).then(a.city.cmp(&b.city)));
    markets.truncate(TOP_MARKETS);
    (total.round() as u32, markets)
}

/// One city pair a route serves, for the route popup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RouteInfoMarket {
    /// IATA code of the first stop of the pair.
    pub from_code: String,
    /// IATA code of the second stop of the pair.
    pub to_code: String,
    /// Airport-to-airport distance. Unit: km.
    pub distance_km: u32,
    /// Fare per cabin class (first, business, premium economy, economy
    /// base) on this route, `None` for a class it does not sell; the whole
    /// array is `None` for another airline's route without market
    /// intelligence. Unit: cents.
    pub fares_cents: Option<[Option<i64>; 4]>,
    /// Last month's demand, both directions, all carriers, if any airline flew it.
    pub last_month_demand: Option<u32>,
    /// Airlines that flew passengers between the two cities last month,
    /// most passengers first. Without market intelligence only the viewer.
    pub carriers: Vec<MarketCarrier>,
}

/// Another route serving one of the same city pairs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CompetingRoute {
    /// The route.
    pub route: RouteId,
    /// Its airline.
    pub airline: AirlineId,
    /// The airline's name.
    pub airline_name: String,
    /// Whether it is the viewer's route.
    pub is_self: bool,
    /// IATA codes of its stops in outbound order.
    pub stop_codes: Vec<String>,
    /// The shared city pairs, as "AAA-BBB" airport code pairs of this route.
    pub shared_markets: Vec<String>,
    /// Round trips per week the airline wants to fly.
    pub weekly_round_trips: u32,
    /// Aircraft type codes flying it.
    pub aircraft_types: Vec<String>,
    /// Fare level per cabin class (first, business, premium economy,
    /// economy). Unit: basis points of the class's suggested fare.
    pub fare_levels_bp: [u16; 4],
    /// Fare per cabin class (first, business, premium economy, economy
    /// base) in the first shared market, `None` for a class it does not
    /// sell. Unit: cents.
    pub fares_cents: [Option<i64>; 4],
    /// Class of the route by its longest market.
    pub route_class: RouteClass,
    /// Last month's passengers, if it flew.
    pub passengers: Option<u32>,
    /// Last month's load factor, if it flew. Unit: basis points.
    pub load_factor_bp: Option<u32>,
    /// Last month's revenue, if it flew. Unit: cents.
    pub revenue_cents: Option<i64>,
    /// Last month's profit, if it flew. Unit: cents.
    pub profit_cents: Option<i64>,
}

/// What the map's route popup shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RouteInfo {
    /// The route.
    pub route: RouteId,
    /// Its airline.
    pub airline: AirlineId,
    /// The airline's name.
    pub airline_name: String,
    /// Whether it is the viewer's route.
    pub is_own: bool,
    /// IATA codes of its stops in outbound order.
    pub stop_codes: Vec<String>,
    /// Length flown one way. Unit: km.
    pub distance_km: u32,
    /// Class of the route by its longest market.
    pub route_class: RouteClass,
    /// The route's list row (frequency, fares, last month's results);
    /// `None` for another airline's route without market intelligence.
    pub row: Option<RouteRow>,
    /// City pairs the route serves, in stop order.
    pub markets: Vec<RouteInfoMarket>,
    /// Other routes serving any of those city pairs, the viewer's included,
    /// most passengers first; `None` without market intelligence.
    pub competing: Option<Vec<CompetingRoute>>,
    /// Whether the viewer has market intelligence.
    pub has_intel: bool,
    /// The VP role that unlocks market intelligence.
    pub intel_role: VpRole,
}

/// City pairs of a route that are markets: (stop i, stop j, cities).
fn route_pairs(route: &Route, data: &GameData) -> Vec<(usize, usize, (CityId, CityId))> {
    let mut pairs = Vec::new();
    for i in 0..route.stops.len() {
        for j in i + 1..route.stops.len() {
            let (ci, cj) = (route.stop_cities[i], route.stop_cities[j]);
            if ci != cj && data.market_id(ci, cj).is_some() && data.market_id(cj, ci).is_some() {
                pairs.push((i, j, (ci, cj)));
            }
        }
    }
    pairs
}

/// Fares of every cabin class a route sells in a market of `distance_km`:
/// first, business, premium economy, economy base; `None` for a class
/// without seats on any assigned configuration.
fn class_fares(route: &Route, data: &GameData, distance_km: u32) -> [Option<i64>; 4] {
    let (base, _, premium) = market_fares(distance_km, &route.fare_levels_bp, data);
    let fares = [premium[0], premium[1], premium[2], base];
    std::array::from_fn(|c| {
        route
            .assignments
            .iter()
            .any(|a| config_view(a.config, data).seats[c] > 0)
            .then_some(fares[c])
    })
}

fn stop_km(route: &Route, data: &GameData, i: usize, j: usize) -> u32 {
    great_circle_km(
        data.airport(route.stops[i]).position,
        data.airport(route.stops[j]).position,
    )
    .round() as u32
}

/// Builds the map popup of any open route.
///
/// # Arguments
/// * `world` - The preview world (queued commands applied).
/// * `viewer` - The player's airline.
/// * `route` - The route, the viewer's or another airline's.
/// * `last` - Last month's report.
///
/// Returns `None` if the route does not exist or is closed.
pub fn route_info(
    world: &World,
    data: &GameData,
    viewer: AirlineId,
    route: RouteId,
    last: Option<&TurnReport>,
) -> Option<RouteInfo> {
    let r = world.route(route).filter(|r| r.is_open)?;
    let intel = has_intel(world, data, viewer);
    let is_own = r.airline == viewer;
    let visible = is_own || intel;
    let pairs = route_pairs(r, data);
    let markets = pairs
        .iter()
        .map(|&(i, j, cities)| {
            let distance_km = stop_km(r, data, i, j);
            let mut carriers = last.map_or_else(Vec::new, |rep| market_carriers(world, rep, cities, data));
            visible_carriers(&mut carriers, intel, viewer);
            RouteInfoMarket {
                from_code: data.airport(r.stops[i]).iata_code.clone(),
                to_code: data.airport(r.stops[j]).iata_code.clone(),
                distance_km,
                fares_cents: visible.then(|| class_fares(r, data, distance_km)),
                last_month_demand: last.and_then(|rep| pair_demand(rep, data, cities)),
                carriers,
            }
        })
        .collect();
    let row = visible.then(|| {
        let scheduled = scheduled_round_trips(world, data, r.airline);
        route_row(r, data, &scheduled, last)
    });
    let competing = intel.then(|| competing_routes(world, data, viewer, r, &pairs, last));
    Some(RouteInfo {
        route,
        airline: r.airline,
        airline_name: world.airline(r.airline).map_or_else(String::new, |a| a.name.clone()),
        is_own,
        stop_codes: stop_codes(&r.stops, data),
        distance_km: r.flown_km(),
        route_class: route_class(r, data),
        row,
        markets,
        competing,
        has_intel: intel,
        intel_role: data.rules.vp.intel_role,
    })
}

/// Last month's demand of a city pair, both directions, if any route flew it.
fn pair_demand(report: &TurnReport, data: &GameData, cities: (CityId, CityId)) -> Option<u32> {
    let ids = [data.market_id(cities.0, cities.1), data.market_id(cities.1, cities.0)];
    let mut demand: BTreeMap<_, u32> = BTreeMap::new();
    for route in &report.routes {
        for m in route.markets.iter().filter(|m| ids.contains(&Some(m.market))) {
            demand.insert(m.market, m.market_demand);
        }
    }
    (!demand.is_empty()).then(|| demand.values().sum())
}

/// Every other open route that serves one of `pairs`.
fn competing_routes(
    world: &World,
    data: &GameData,
    viewer: AirlineId,
    route: &Route,
    pairs: &[(usize, usize, (CityId, CityId))],
    last: Option<&TurnReport>,
) -> Vec<CompetingRoute> {
    let mut out = Vec::new();
    for other in world.routes.iter().filter(|x| x.is_open && x.id != route.id) {
        let Some(airline) = world.airline(other.airline).filter(|a| !a.dissolved) else {
            continue;
        };
        let shared: Vec<(usize, usize)> = route_pairs(other, data)
            .into_iter()
            .filter(|&(_, _, (a, b))| pairs.iter().any(|&(_, _, p)| p == (a, b) || p == (b, a)))
            .map(|(i, j, _)| (i, j))
            .collect();
        let Some(&(fi, fj)) = shared.first() else {
            continue;
        };
        let month = last.and_then(|rep| route_month(rep, other.id));
        let mut types: Vec<String> = other
            .assignments
            .iter()
            .map(|a| config_view(a.config, data).aircraft_type_code)
            .collect();
        types.dedup();
        out.push(CompetingRoute {
            route: other.id,
            airline: other.airline,
            airline_name: airline.name.clone(),
            is_self: other.airline == viewer,
            stop_codes: stop_codes(&other.stops, data),
            shared_markets: shared
                .iter()
                .map(|&(i, j)| {
                    format!(
                        "{}-{}",
                        data.airport(other.stops[i]).iata_code,
                        data.airport(other.stops[j]).iata_code
                    )
                })
                .collect(),
            weekly_round_trips: other.weekly_round_trips(),
            aircraft_types: types,
            fare_levels_bp: other.fare_levels_bp,
            fares_cents: class_fares(other, data, stop_km(other, data, fi, fj)),
            route_class: route_class(other, data),
            passengers: month.map(|m| m.outlook.passengers),
            load_factor_bp: month.map(|m| m.outlook.load_factor_bp),
            revenue_cents: month.map(|m| m.outlook.revenue_cents),
            profit_cents: month.map(|m| m.outlook.profit_cents),
        });
    }
    out.sort_by(|a, b| {
        b.passengers
            .unwrap_or(0)
            .cmp(&a.passengers.unwrap_or(0))
            .then(a.route.cmp(&b.route))
    });
    out
}

/// Aircraft of one type and cabin configuration in an airline's fleet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FleetGroup {
    /// Type designator, e.g. "A320".
    pub aircraft_type_code: String,
    /// Type display name.
    pub aircraft_type_name: String,
    /// Seats per class (first, business, premium economy, economy).
    pub seats: [u32; 4],
    /// Aircraft delivered.
    pub in_service: u32,
    /// Aircraft on order.
    pub on_order: u32,
    /// Delivered aircraft that are leased.
    pub leased: u32,
    /// Average age of delivered aircraft. Unit: months.
    pub average_age_months: u32,
}

/// What the Competitors screen shows when an airline is opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CompetitorDetail {
    /// The airline.
    pub airline: AirlineId,
    /// Its name.
    pub name: String,
    /// Whether it is the viewer.
    pub is_self: bool,
    /// The month the routes' results are from, if a month was played.
    pub results_month: Option<GameDate>,
    /// Open routes, in ID order; `None` without market intelligence.
    pub routes: Option<Vec<RouteRow>>,
    /// Fleet by type and configuration, most aircraft first; `None`
    /// without market intelligence.
    pub fleet: Option<Vec<FleetGroup>>,
    /// The VP role that unlocks market intelligence.
    pub intel_role: VpRole,
}

/// Builds one airline's detail for the Competitors screen.
///
/// # Arguments
/// * `world` - The preview world (queued commands applied).
/// * `viewer` - The player's airline; it always sees its own detail.
/// * `airline` - The airline to open.
/// * `last` - Last month's report.
///
/// Returns `None` if the airline does not exist.
pub fn competitor_detail(
    world: &World,
    data: &GameData,
    viewer: AirlineId,
    airline: AirlineId,
    last: Option<&TurnReport>,
) -> Option<CompetitorDetail> {
    let a = world.airline(airline)?;
    let visible = airline == viewer || has_intel(world, data, viewer);
    Some(CompetitorDetail {
        airline,
        name: a.name.clone(),
        is_self: airline == viewer,
        results_month: last.map(|r| r.date),
        routes: visible.then(|| route_list(world, data, airline, last)),
        fleet: visible.then(|| fleet_groups(world, data, airline)),
        intel_role: data.rules.vp.intel_role,
    })
}

fn fleet_groups(world: &World, data: &GameData, airline: AirlineId) -> Vec<FleetGroup> {
    let mut groups: BTreeMap<(String, [u32; 4]), (FleetGroup, u64)> = BTreeMap::new();
    for row in fleet(world, data, airline) {
        let key = (row.aircraft_type_code.clone(), row.config.seats);
        let (group, age_sum) = groups.entry(key).or_insert_with(|| {
            (
                FleetGroup {
                    aircraft_type_code: row.aircraft_type_code.clone(),
                    aircraft_type_name: data.aircraft_type(row.aircraft_type).name.clone(),
                    seats: row.config.seats,
                    in_service: 0,
                    on_order: 0,
                    leased: 0,
                    average_age_months: 0,
                },
                0,
            )
        });
        if row.delivery.is_some() {
            group.on_order += 1;
            continue;
        }
        group.in_service += 1;
        *age_sum += u64::from(row.age_months);
        if matches!(row.ownership, OwnershipView::DryLease { .. }) {
            group.leased += 1;
        }
    }
    let mut out: Vec<FleetGroup> = groups
        .into_values()
        .map(|(mut g, age_sum)| {
            g.average_age_months = age_sum.checked_div(u64::from(g.in_service)).unwrap_or(0) as u32;
            g
        })
        .collect();
    out.sort_by(|a, b| {
        (b.in_service + b.on_order)
            .cmp(&(a.in_service + a.on_order))
            .then(a.aircraft_type_code.cmp(&b.aircraft_type_code))
    });
    out
}

/// Keeps only the viewer's carriers in a market list unless it has market
/// intelligence. Used by the route detail screen.
pub(crate) fn visible_carriers(carriers: &mut Vec<MarketCarrier>, intel: bool, viewer: AirlineId) {
    if !intel {
        carriers.retain(|c| c.airline == viewer);
    }
}
