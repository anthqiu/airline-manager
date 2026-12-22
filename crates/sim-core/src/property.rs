//! Airport property, stadium naming rights and brand awareness per city
//! (gameplay design doc, M4 decision: lounges, hotels, parking/retail and
//! stadium naming rights; per-city brand awareness).
//!
//! * A **lounge** makes first and business passengers departing or
//!   connecting at its airport choose the airline more often: the share model
//!   adds `share.*.lounge` to the airline's utility (stage 7). It costs
//!   upkeep and a fee per visit.
//! * A **hotel** sells rooms to the city's visitors; occupancy follows the
//!   city's economy, leisure season and epidemics.
//! * A **parking and retail concession** earns a margin on each of the
//!   airline's passengers departing or connecting at the airport.
//! * **Stadium naming rights** in a large city raise the airline's brand
//!   **awareness** there, which the share model adds (`share.*.awareness`)
//!   to every market starting in that city, and only there. Hotels add a
//!   little awareness too. Awareness moves toward its target each month.
//!
//! Building a property is a capital payment; its book value depreciates
//! straight-line in stage 9 and it earns nothing until it opens. Naming
//! rights are a monthly fee ([`Ledger::sponsorship_cents`]).
//!
//! # Determinism
//! Airlines, properties and cities are visited in stored (ID) order; all
//! amounts are rounded to whole cents as soon as they are computed.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::airport::{Airport, AirportSize};
use crate::city::City;
use crate::demand::DemandConditions;
use crate::finance::Ledger;
use crate::game_data::GameData;
use crate::ids::{AirlineId, AirportId, CityId};
use crate::report::{TurnEvent, TurnReport};
use crate::rules::Rules;
use crate::world::World;

/// A kind of airport property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum PropertyKind {
    /// A lounge for first and business passengers.
    Lounge,
    /// An airport hotel.
    Hotel,
    /// Parking and retail concessions.
    Retail,
}

impl PropertyKind {
    /// Every kind, in display order.
    pub const ALL: [PropertyKind; 3] = [PropertyKind::Lounge, PropertyKind::Hotel, PropertyKind::Retail];
}

/// A property an airline owns at an airport. One of each kind per airport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct Property {
    /// What it is.
    pub kind: PropertyKind,
    /// Where it is.
    pub airport: AirportId,
    /// Turn index in which it opens (it is being built before).
    pub opens_turn: u32,
    /// What it cost to build. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub cost_cents: i64,
    /// Book value: the cost less depreciation since it opened. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub book_value_cents: i64,
}

impl Property {
    /// Whether it is open in turn `turn`.
    pub fn is_open(&self, turn: u32) -> bool {
        turn >= self.opens_turn
    }
}

/// A stadium naming rights contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct NamingRights {
    /// The city whose stadium carries the airline's name.
    pub city: CityId,
    /// Last turn index the contract runs (inclusive).
    pub until_turn: u32,
    /// Fee per month. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub fee_cents_per_month: i64,
}

/// An airline's brand awareness in one city.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CityAwareness {
    /// The city.
    pub city: CityId,
    /// Awareness, 0..=10000. Unit: basis points.
    pub level_bp: u16,
}

/// What one property earned and cost in a month.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PropertyReport {
    /// The owner.
    pub airline: AirlineId,
    /// What it is.
    pub kind: PropertyKind,
    /// Where it is.
    pub airport: AirportId,
    /// Revenue (hotel rooms, concession margin). Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub revenue_cents: i64,
    /// Running costs (upkeep, lounge visits, hotel operation). Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub costs_cents: i64,
    /// Depreciation. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub depreciation_cents: i64,
    /// Lounge visits or passengers the concession served; rooms sold for a hotel.
    pub customers: u32,
}

/// Passengers of one airline at one airport in a month.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AirportTraffic {
    /// Passengers departing or connecting there.
    pub departing: u32,
    /// Of them, in first or business: the lounge's guests.
    pub premium: u32,
}

/// One airline's passengers at one airport in a month, for the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AirportPassengers {
    /// The airline.
    pub airline: AirlineId,
    /// The airport.
    pub airport: AirportId,
    /// Passengers departing or connecting there.
    pub departing: u32,
    /// Of them, in first or business.
    pub premium: u32,
}

/// Index into by-size arrays of `[property]`: 0 for a large airport, 1 for a medium one.
fn size_index(airport: &Airport) -> usize {
    match airport.size {
        AirportSize::Large => 0,
        AirportSize::Medium => 1,
    }
}

/// What a property costs to build at an airport. Unit: cents.
pub fn build_cost_cents(kind: PropertyKind, airport: &Airport, rules: &Rules) -> i64 {
    let p = &rules.property;
    let i = size_index(airport);
    match kind {
        PropertyKind::Lounge => p.lounge.build_cents[i],
        PropertyKind::Hotel => p.hotel.build_cents[i],
        PropertyKind::Retail => p.retail.build_cents[i],
    }
}

/// Turns from the order until a property opens.
pub fn build_turns(kind: PropertyKind, rules: &Rules) -> u32 {
    let p = &rules.property;
    match kind {
        PropertyKind::Lounge => p.lounge.build_turns,
        PropertyKind::Hotel => p.hotel.build_turns,
        PropertyKind::Retail => p.retail.build_turns,
    }
}

/// Fixed running cost of a property per month. Unit: cents.
pub fn upkeep_cents(kind: PropertyKind, airport: &Airport, rules: &Rules) -> i64 {
    let p = &rules.property;
    let i = size_index(airport);
    match kind {
        PropertyKind::Lounge => p.lounge.upkeep_cents_per_month[i],
        PropertyKind::Hotel => 0,
        PropertyKind::Retail => p.retail.upkeep_cents_per_month[i],
    }
}

/// Monthly depreciation of a property: its cost over its life. Unit: cents.
pub fn monthly_depreciation_cents(property: &Property, rules: &Rules) -> i64 {
    let p = &rules.property;
    let years = match property.kind {
        PropertyKind::Lounge => p.lounge.life_years,
        PropertyKind::Hotel => p.hotel.life_years,
        PropertyKind::Retail => p.retail.life_years,
    };
    (property.cost_cents / (i64::from(years) * 12)).min(property.book_value_cents)
}

/// What selling a property pays: the resale share of its book value. Unit: cents.
pub fn sale_proceeds_cents(property: &Property, rules: &Rules) -> i64 {
    (property.book_value_cents as f64 * rules.property.resale_share).round() as i64
}

/// Whether a city has a stadium whose naming rights are for sale.
pub fn has_stadium(city: &City, rules: &Rules) -> bool {
    city.population_thousands >= rules.property.naming.min_population_thousands
}

/// Monthly fee of a city's stadium naming rights. Unit: cents.
///
/// # Determinism
/// Uses `libm::pow`.
pub fn naming_fee_cents(city: &City, rules: &Rules) -> i64 {
    let n = &rules.property.naming;
    let millions = f64::from(city.population_thousands) / 1000.0;
    (n.fee_cents_per_month as f64 * libm::pow(millions, n.population_exponent) * city.income_index).round() as i64
}

/// What ending a naming rights contract in turn `turn` costs: the cancel
/// share of the fees still due, this month's included. Unit: cents.
pub fn cancel_cost_cents(rights: &NamingRights, turn: u32, rules: &Rules) -> i64 {
    let months = i64::from((rights.until_turn + 1).saturating_sub(turn));
    (rights.fee_cents_per_month as f64 * months as f64 * rules.property.naming.cancel_share).round() as i64
}

/// The airline holding a city's stadium naming rights, if any.
pub fn naming_holder(world: &World, city: CityId) -> Option<AirlineId> {
    world
        .airlines
        .iter()
        .find(|a| !a.bankrupt && a.naming_rights.iter().any(|n| n.city == city))
        .map(|a| a.id)
}

/// Whether the airline has an open route stopping at the airport.
pub fn serves_airport(world: &World, airline: AirlineId, airport: AirportId) -> bool {
    world.routes_at(airline, airport).next().is_some()
}

/// Whether the airline has an open route stopping at one of the city's airports.
pub fn serves_city(world: &World, data: &GameData, airline: AirlineId, city: CityId) -> bool {
    data.city(city)
        .airports
        .iter()
        .any(|&a| serves_airport(world, airline, a))
}

/// Lounges and awareness the share model reads in stage 7.
#[derive(Debug, Clone, Default)]
pub struct ShareEffects {
    lounges: BTreeSet<(AirlineId, AirportId)>,
    awareness: BTreeMap<(AirlineId, CityId), f64>,
}

impl ShareEffects {
    /// Open lounges and awareness of every active airline in `world`.
    pub fn of(world: &World) -> ShareEffects {
        let turn = world.date.turn_index();
        let mut effects = ShareEffects::default();
        for airline in world.airlines.iter().filter(|a| !a.bankrupt) {
            for p in &airline.properties {
                if p.kind == PropertyKind::Lounge && p.is_open(turn) {
                    effects.lounges.insert((airline.id, p.airport));
                }
            }
            for a in &airline.awareness {
                effects
                    .awareness
                    .insert((airline.id, a.city), f64::from(a.level_bp) / 10_000.0);
            }
        }
        effects
    }

    /// 1.0 when the airline has an open lounge at the airport, else 0.0.
    pub fn lounge(&self, airline: AirlineId, airport: AirportId) -> f64 {
        if self.lounges.contains(&(airline, airport)) {
            1.0
        } else {
            0.0
        }
    }

    /// The airline's awareness in the city, 0..1.
    pub fn awareness(&self, airline: AirlineId, city: CityId) -> f64 {
        self.awareness.get(&(airline, city)).copied().unwrap_or(0.0)
    }
}

/// How busy a city's hotels are this month relative to a neutral month: its
/// economy index, epidemic travel factor and leisure season factor.
pub fn hotel_demand_factor(city: &City, conditions: &DemandConditions<'_>) -> f64 {
    let (economy, _) = conditions.market_terms(city, city);
    let travel = conditions.travel_factor(city, city);
    let season = conditions
        .curves
        .get(city.season_curve)
        .and_then(|c| c.factors.get(conditions.month_index))
        .copied()
        .unwrap_or(1.0);
    economy * travel * season
}

/// Rooms a hotel sells in a month and its room revenue. Unit: rooms, cents.
pub fn hotel_month(airport: &Airport, city: Option<&City>, factor: f64, days: u32, rules: &Rules) -> (u32, i64) {
    let h = &rules.property.hotel;
    let rooms = h.rooms[size_index(airport)];
    let occupancy = (h.occupancy * factor).clamp(0.0, h.max_occupancy);
    let sold = (f64::from(rooms) * f64::from(days) * occupancy).round() as u32;
    let income = city.map_or(1.0, |c| c.income_index);
    let rate = (h.room_rate_cents as f64 * income).round() as i64;
    (sold, i64::from(sold) * rate)
}

/// One month of every airline's properties and naming rights (stage 9):
/// revenue, running costs, fees and depreciation, which lowers each open
/// property's book value.
///
/// # Arguments
/// * `world` - The world; properties' book values change.
/// * `data` - Airports, cities and rules.
/// * `conditions` - This month's demand conditions, for hotel occupancy.
/// * `traffic` - Each airline's passengers per airport this month, indexed by airline.
/// * `days` - Days in the month.
///
/// # Returns
/// A ledger per airline (indexed by airline) and a report per property.
pub fn settle_month(
    world: &mut World,
    data: &GameData,
    conditions: &DemandConditions<'_>,
    traffic: &[BTreeMap<AirportId, AirportTraffic>],
    days: u32,
) -> (Vec<Ledger>, Vec<PropertyReport>) {
    let rules = &data.rules;
    let turn = world.date.turn_index();
    let mut ledgers = vec![Ledger::default(); world.airlines.len()];
    let mut reports = Vec::new();
    for (a, airline) in world.airlines.iter_mut().enumerate() {
        if airline.bankrupt {
            continue;
        }
        let ledger = &mut ledgers[a];
        for n in &airline.naming_rights {
            ledger.sponsorship_cents += n.fee_cents_per_month;
        }
        for property in &mut airline.properties {
            if !property.is_open(turn) {
                continue;
            }
            let airport = data.airport(property.airport);
            let city = data.airport_city[property.airport.index()].map(|c| data.city(c));
            let seen = traffic
                .get(a)
                .and_then(|t| t.get(&property.airport))
                .copied()
                .unwrap_or_default();
            let income = city.map_or(1.0, |c| c.income_index);
            let upkeep = upkeep_cents(property.kind, airport, rules);
            let (customers, revenue, costs) = match property.kind {
                PropertyKind::Lounge => (
                    seen.premium,
                    0,
                    upkeep + i64::from(seen.premium) * rules.property.lounge.cents_per_visit,
                ),
                PropertyKind::Hotel => {
                    let factor = city.map_or(1.0, |c| hotel_demand_factor(c, conditions));
                    let (rooms, revenue) = hotel_month(airport, city, factor, days, rules);
                    let running = (revenue as f64 * rules.property.hotel.operating_share).round() as i64;
                    (rooms, revenue, upkeep + running)
                }
                PropertyKind::Retail => {
                    let margin = (rules.property.retail.cents_per_passenger as f64 * income).round() as i64;
                    (seen.departing, i64::from(seen.departing) * margin, upkeep)
                }
            };
            let depreciation = monthly_depreciation_cents(property, rules);
            property.book_value_cents -= depreciation;
            ledger.property_revenue_cents += revenue;
            ledger.property_cents += costs;
            ledger.depreciation_cents += depreciation;
            reports.push(PropertyReport {
                airline: airline.id,
                kind: property.kind,
                airport: property.airport,
                revenue_cents: revenue,
                costs_cents: costs,
                depreciation_cents: depreciation,
                customers,
            });
        }
    }
    (ledgers, reports)
}

/// The awareness an airline's marketing aims at in a city, 0..1.
fn awareness_target(world: &World, data: &GameData, airline: usize, city: CityId) -> f64 {
    let rules = &data.rules.property.awareness;
    let a = &world.airlines[airline];
    let naming = if a.naming_rights.iter().any(|n| n.city == city) {
        rules.naming_target
    } else {
        0.0
    };
    let turn = world.date.turn_index();
    let hotels = a
        .properties
        .iter()
        .filter(|p| {
            p.kind == PropertyKind::Hotel && p.is_open(turn) && data.airport_city[p.airport.index()] == Some(city)
        })
        .count();
    (naming + rules.hotel_target * hotels as f64).min(1.0)
}

/// End-of-month property bookkeeping (stage 10, before the calendar moves):
/// moves each airline's awareness toward its target, ends naming rights
/// whose term is over and reports properties that open next month.
///
/// # Determinism
/// Cities are visited in ID order; levels are rounded to whole basis points.
pub fn step_month(world: &mut World, data: &GameData, events: &mut Vec<TurnEvent>) {
    let rules = &data.rules.property.awareness;
    let turn = world.date.turn_index();
    for a in 0..world.airlines.len() {
        if world.airlines[a].bankrupt {
            continue;
        }
        let mut cities: BTreeSet<CityId> = world.airlines[a].awareness.iter().map(|x| x.city).collect();
        cities.extend(world.airlines[a].naming_rights.iter().map(|n| n.city));
        cities.extend(
            world.airlines[a]
                .properties
                .iter()
                .filter(|p| p.kind == PropertyKind::Hotel)
                .filter_map(|p| data.airport_city[p.airport.index()]),
        );
        let mut next = Vec::new();
        for city in cities {
            let target = awareness_target(world, data, a, city);
            let level = world.airlines[a]
                .awareness
                .iter()
                .find(|x| x.city == city)
                .map_or(0.0, |x| f64::from(x.level_bp) / 10_000.0);
            let rate = if target > level { rules.grow } else { rules.fade };
            let moved = level + rate * (target - level);
            let level_bp = (moved * 10_000.0).round().clamp(0.0, 10_000.0) as u16;
            // A level that has faded to nothing is dropped.
            if level_bp >= 10 || target > 0.0 {
                next.push(CityAwareness { city, level_bp });
            }
        }
        let airline = &mut world.airlines[a];
        airline.awareness = next;
        let id = airline.id;
        airline.naming_rights.retain(|n| {
            let running = n.until_turn > turn;
            if !running {
                events.push(TurnEvent::NamingRightsEnded {
                    airline: id,
                    city: n.city,
                });
            }
            running
        });
        for p in &airline.properties {
            if p.opens_turn == turn + 1 {
                events.push(TurnEvent::PropertyOpened {
                    airline: id,
                    property: p.kind,
                    airport: p.airport,
                });
            }
        }
    }
}

/// Lets go of a failed airline's properties and naming rights: they are
/// sold off with the airline's other assets and its stadiums are free again.
pub fn release(world: &mut World, airline: AirlineId) {
    if let Some(a) = world.airlines.get_mut(airline.index()) {
        a.properties.clear();
        a.naming_rights.clear();
        a.awareness.clear();
    }
}

/// One property on the property screen.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PropertyView {
    /// The property.
    pub property: Property,
    /// IATA code of its airport.
    pub iata_code: String,
    /// Turns until it opens; 0 when it is open.
    pub turns_to_open: u32,
    /// What selling it now pays. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub sale_proceeds_cents: i64,
    /// Last month's results, if it was open.
    pub last_month: Option<PropertyReport>,
}

/// One kind of property an airline could build at an airport, with an
/// estimate of a month at last month's traffic.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct BuildOption {
    /// What.
    pub kind: PropertyKind,
    /// Price to build. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub cost_cents: i64,
    /// Turns until it opens.
    pub build_turns: u32,
    /// Estimated revenue in a neutral month. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub revenue_cents: i64,
    /// Estimated running costs in such a month. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub costs_cents: i64,
    /// Depreciation per month. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub depreciation_cents: i64,
    /// Whether the airline already has one there.
    pub is_owned: bool,
}

/// An airport the airline flies from, with what it could build there.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AirportProperty {
    /// The airport.
    pub airport: AirportId,
    /// Its IATA code.
    pub iata_code: String,
    /// Its name.
    pub name: String,
    /// The airline's passengers departing or connecting there last month.
    pub passengers: u32,
    /// Of them, in first or business.
    pub premium_passengers: u32,
    /// One entry per [`PropertyKind`], in [`PropertyKind::ALL`] order.
    pub options: Vec<BuildOption>,
}

/// A stadium in a city the airline serves.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct StadiumView {
    /// The city.
    pub city: CityId,
    /// Its name.
    pub name: String,
    /// Its population. Unit: thousands.
    pub population_thousands: u32,
    /// Monthly fee of a new contract. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub fee_cents: i64,
    /// The airline whose name is on it, if any.
    pub holder: Option<AirlineId>,
    /// That airline's name.
    pub holder_name: Option<String>,
    /// The viewer's contract, if it holds it.
    pub contract: Option<NamingRights>,
    /// Months the viewer's contract still runs, this one included; 0 without one.
    pub months_left: u32,
    /// What ending the viewer's contract now costs. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub cancel_cents: i64,
    /// The viewer's awareness in the city. Unit: basis points.
    pub awareness_bp: u16,
}

/// The airline's brand awareness in one city, for the property screen.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AwarenessView {
    /// The city.
    pub city: CityId,
    /// Its name.
    pub name: String,
    /// Awareness now. Unit: basis points.
    pub level_bp: u16,
    /// Where the airline's marketing is taking it. Unit: basis points.
    pub target_bp: u16,
}

/// The property screen: what the airline owns, could build and sponsors.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PropertyOverview {
    /// Properties owned or being built, by airport then kind.
    pub properties: Vec<PropertyView>,
    /// Airports the airline flies from, busiest first (last month).
    pub airports: Vec<AirportProperty>,
    /// Stadiums for sale or held in cities the airline serves or sponsors,
    /// largest city first.
    pub stadiums: Vec<StadiumView>,
    /// Cities where the airline has awareness, highest first.
    pub awareness: Vec<AwarenessView>,
    /// Length of a naming rights contract. Unit: turns.
    pub naming_term_turns: u32,
    /// Share of the fees still due that ending a contract costs. Unit: basis points.
    pub naming_cancel_bp: u16,
    /// Last month's property revenue. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub revenue_last_month_cents: i64,
    /// Last month's property running costs, fees and depreciation. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub costs_last_month_cents: i64,
}

/// A neutral month's estimate of one property at an airport.
///
/// # Returns
/// Revenue and running costs. Unit: cents.
pub fn estimate_month(
    kind: PropertyKind,
    airport: &Airport,
    city: Option<&City>,
    seen: AirportTraffic,
    rules: &Rules,
) -> (i64, i64) {
    let upkeep = upkeep_cents(kind, airport, rules);
    let income = city.map_or(1.0, |c| c.income_index);
    match kind {
        PropertyKind::Lounge => (
            0,
            upkeep + i64::from(seen.premium) * rules.property.lounge.cents_per_visit,
        ),
        PropertyKind::Hotel => {
            let (_, revenue) = hotel_month(airport, city, 1.0, 30, rules);
            (
                revenue,
                upkeep + (revenue as f64 * rules.property.hotel.operating_share).round() as i64,
            )
        }
        PropertyKind::Retail => {
            let margin = (rules.property.retail.cents_per_passenger as f64 * income).round() as i64;
            (i64::from(seen.departing) * margin, upkeep)
        }
    }
}

/// Last month's passengers of one airline per airport, from a report.
pub fn traffic_of(report: Option<&TurnReport>, airline: AirlineId) -> BTreeMap<AirportId, AirportTraffic> {
    report
        .map(|r| {
            r.airport_passengers
                .iter()
                .filter(|p| p.airline == airline)
                .map(|p| {
                    (
                        p.airport,
                        AirportTraffic {
                            departing: p.departing,
                            premium: p.premium,
                        },
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Builds the property screen for one airline.
///
/// # Arguments
/// * `world` - The world as the player sees it.
/// * `data` - Airports, cities and rules.
/// * `viewer` - The airline.
/// * `last` - Last month's report, for traffic and results.
///
/// # Returns
/// `None` when the airline does not exist.
pub fn property_overview(
    world: &World,
    data: &GameData,
    viewer: AirlineId,
    last: Option<&TurnReport>,
) -> Option<PropertyOverview> {
    let airline = world.airline(viewer)?;
    let rules = &data.rules;
    let turn = world.date.turn_index();
    let traffic = traffic_of(last, viewer);
    let properties = airline
        .properties
        .iter()
        .map(|p| PropertyView {
            property: *p,
            iata_code: data.airport(p.airport).iata_code.clone(),
            turns_to_open: p.opens_turn.saturating_sub(turn),
            sale_proceeds_cents: sale_proceeds_cents(p, rules),
            last_month: last.and_then(|r| {
                r.properties
                    .iter()
                    .find(|x| x.airline == viewer && x.airport == p.airport && x.kind == p.kind)
                    .copied()
            }),
        })
        .collect();
    let mut served: BTreeSet<AirportId> = BTreeSet::new();
    for route in world.open_routes(viewer) {
        served.extend(route.stops.iter().copied());
    }
    let mut airports: Vec<AirportProperty> = served
        .iter()
        .map(|&id| {
            let airport = data.airport(id);
            let city = data.airport_city[id.index()].map(|c| data.city(c));
            let seen = traffic.get(&id).copied().unwrap_or_default();
            let options = PropertyKind::ALL
                .into_iter()
                .map(|kind| {
                    let cost = build_cost_cents(kind, airport, rules);
                    let (revenue, costs) = estimate_month(kind, airport, city, seen, rules);
                    let probe = Property {
                        kind,
                        airport: id,
                        opens_turn: 0,
                        cost_cents: cost,
                        book_value_cents: cost,
                    };
                    BuildOption {
                        kind,
                        cost_cents: cost,
                        build_turns: build_turns(kind, rules),
                        revenue_cents: revenue,
                        costs_cents: costs,
                        depreciation_cents: monthly_depreciation_cents(&probe, rules),
                        is_owned: airline.properties.iter().any(|p| p.airport == id && p.kind == kind),
                    }
                })
                .collect();
            AirportProperty {
                airport: id,
                iata_code: airport.iata_code.clone(),
                name: airport.name.clone(),
                passengers: seen.departing,
                premium_passengers: seen.premium,
                options,
            }
        })
        .collect();
    airports.sort_by(|a, b| b.passengers.cmp(&a.passengers).then(a.airport.cmp(&b.airport)));
    let awareness_of = |city: CityId| {
        airline
            .awareness
            .iter()
            .find(|x| x.city == city)
            .map_or(0, |x| x.level_bp)
    };
    let mut cities: BTreeSet<CityId> = served.iter().filter_map(|a| data.airport_city[a.index()]).collect();
    cities.extend(airline.naming_rights.iter().map(|n| n.city));
    let mut stadiums: Vec<StadiumView> = cities
        .into_iter()
        .filter(|&c| has_stadium(data.city(c), rules))
        .map(|c| {
            let city = data.city(c);
            let holder = naming_holder(world, c);
            let contract = airline.naming_rights.iter().find(|n| n.city == c).copied();
            StadiumView {
                city: c,
                name: city.name.clone(),
                population_thousands: city.population_thousands,
                fee_cents: naming_fee_cents(city, rules),
                holder,
                holder_name: holder.and_then(|h| world.airline(h)).map(|a| a.name.clone()),
                months_left: contract.map_or(0, |n| (n.until_turn + 1).saturating_sub(turn)),
                cancel_cents: contract.map_or(0, |n| cancel_cost_cents(&n, turn, rules)),
                contract,
                awareness_bp: awareness_of(c),
            }
        })
        .collect();
    stadiums.sort_by(|a, b| {
        b.population_thousands
            .cmp(&a.population_thousands)
            .then(a.city.cmp(&b.city))
    });
    let index = viewer.index();
    let mut awareness: Vec<AwarenessView> = airline
        .awareness
        .iter()
        .map(|x| AwarenessView {
            city: x.city,
            name: data.city(x.city).name.clone(),
            level_bp: x.level_bp,
            target_bp: (awareness_target(world, data, index, x.city) * 10_000.0).round() as u16,
        })
        .collect();
    awareness.sort_by(|a, b| b.level_bp.cmp(&a.level_bp).then(a.city.cmp(&b.city)));
    let last_ledger = last.and_then(|r| r.airlines.get(index)).map(|r| r.ledger);
    let last_depreciation: i64 = last
        .map(|r| {
            r.properties
                .iter()
                .filter(|p| p.airline == viewer)
                .map(|p| p.depreciation_cents)
                .sum()
        })
        .unwrap_or(0);
    Some(PropertyOverview {
        properties,
        airports,
        stadiums,
        awareness,
        naming_term_turns: rules.property.naming.term_turns,
        naming_cancel_bp: (rules.property.naming.cancel_share * 10_000.0).round() as u16,
        revenue_last_month_cents: last_ledger.map_or(0, |l| l.property_revenue_cents),
        costs_last_month_cents: last_ledger.map_or(0, |l| l.property_cents + l.sponsorship_cents) + last_depreciation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_data::DataSources;

    fn data() -> GameData {
        GameData::load(&DataSources {
            airports_csv: include_str!("../../../data/airports.csv"),
            cities_csv: include_str!("../../../data/cities.csv"),
            aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
            seasonality_csv: include_str!("../../../data/seasonality.csv"),
            rules_toml: include_str!("../../../data/rules.toml"),
        })
        .expect("base data loads")
    }

    #[test]
    fn naming_fees_grow_with_the_city() {
        let data = data();
        let fee = |code: &str| {
            let city = data.cities.iter().find(|c| c.code == code).expect("city");
            naming_fee_cents(city, &data.rules)
        };
        assert!(fee("NYC") > fee("LON"));
        assert!(fee("LON") > fee("LOS"));
        let nyc = data.cities.iter().find(|c| c.code == "NYC").expect("city");
        assert!(has_stadium(nyc, &data.rules));
    }

    #[test]
    fn depreciation_stops_at_zero() {
        let data = data();
        let mut p = Property {
            kind: PropertyKind::Lounge,
            airport: AirportId(0),
            opens_turn: 0,
            cost_cents: 1_800_000,
            book_value_cents: 1_800_000,
        };
        let monthly = monthly_depreciation_cents(&p, &data.rules);
        assert_eq!(
            monthly,
            1_800_000 / (i64::from(data.rules.property.lounge.life_years) * 12)
        );
        p.book_value_cents = 3;
        assert_eq!(monthly_depreciation_cents(&p, &data.rules), 3);
    }

    #[test]
    fn hotels_sell_more_rooms_in_busy_months() {
        let data = data();
        let jfk = data.airport(data.airport_id("JFK").expect("JFK"));
        let (quiet, _) = hotel_month(jfk, None, 0.8, 30, &data.rules);
        let (busy, revenue) = hotel_month(jfk, None, 1.2, 30, &data.rules);
        assert!(busy > quiet);
        assert_eq!(revenue, i64::from(busy) * data.rules.property.hotel.room_rate_cents);
        // Never more than the most a hotel can sell.
        let (full, _) = hotel_month(jfk, None, 10.0, 30, &data.rules);
        let cap = f64::from(data.rules.property.hotel.rooms[0]) * 30.0 * data.rules.property.hotel.max_occupancy;
        assert_eq!(full, cap.round() as u32);
    }
}
