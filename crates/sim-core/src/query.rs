//! Read-only queries for the game screens.
//!
//! Every screen of the UI (company overview, route list and detail, fleet,
//! schedule, market lookup, monthly report) reads one of the views built
//! here. They contain display data and numbers the core has already
//! computed, so the UI never has to apply a game rule itself. All views are
//! serialised in camelCase and mirrored to TypeScript by `ts-rs`.

use serde::Serialize;

use crate::airport::AirportSize;
use crate::calendar::GameDate;
use crate::command::{
    CommandError, credit_limit_cents, fare_band, purchase_deposit_cents, sale_proceeds_cents, used_age_range,
};
use crate::demand::{DemandConditions, SegmentDemand, growth_factor, monthly_demand};
use crate::estimate::RouteOutlook;
use crate::finance::Ledger;
use crate::finance::{book_value_at_age_cents, lease_rent_at_age_cents};
use crate::game_data::GameData;
use crate::geo::great_circle_km;
use crate::ids::{AircraftId, AircraftTypeId, AirlineId, AirportId, CityId, RouteId};
use crate::importance::AirportTier;
use crate::report::{TurnEvent, TurnReport};
use crate::schedule::{
    Direction, MINUTES_PER_WEEK, RotationMode, block_minutes, leg_airports, plan_airline, weekly_round_trip_capacity,
};
use crate::world::{AircraftStatus, Ownership, Route, RouteClass, ServiceDefaults, ServicePreset, World};

/// An airport as listed for the map and the new-game base picker.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AirportInfo {
    /// Airport ID.
    pub id: AirportId,
    /// IATA code.
    pub iata_code: String,
    /// Display name.
    pub name: String,
    /// Town or city the airport is in, as written in the airport data.
    pub municipality: String,
    /// ISO 3166-1 alpha-2 country code.
    pub iso_country: String,
    /// Longitude in degrees.
    pub lon_deg: f64,
    /// Latitude in degrees.
    pub lat_deg: f64,
    /// The demand city the airport serves; airports without one cannot be
    /// used for routes.
    pub city: Option<CityId>,
    /// That city's display name.
    pub city_name: Option<String>,
    /// That city's population. Unit: thousands.
    pub city_population_thousands: Option<u32>,
    /// Size class (OurAirports large or medium airport).
    pub size: AirportSize,
    /// World rank by estimated traffic, 1 = busiest.
    pub traffic_rank: u32,
    /// Map tier from the rank: dot size and label priority.
    pub tier: AirportTier,
}

/// Lists every airport, in ID order.
pub fn airports(data: &GameData) -> Vec<AirportInfo> {
    data.airports
        .iter()
        .map(|a| {
            let city = data.airport_city[a.id.index()].map(|c| data.city(c));
            AirportInfo {
                id: a.id,
                iata_code: a.iata_code.clone(),
                name: a.name.clone(),
                municipality: a.municipality.clone(),
                iso_country: a.iso_country.clone(),
                lon_deg: a.position.lon_deg,
                lat_deg: a.position.lat_deg,
                city: city.map(|c| c.id),
                city_name: city.map(|c| c.name.clone()),
                city_population_thousands: city.map(|c| c.population_thousands),
                size: a.size,
                traffic_rank: data.airport_importance[a.id.index()].rank,
                tier: data.airport_importance[a.id.index()].tier,
            }
        })
        .collect()
}

/// An aircraft type as offered for lease or purchase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AircraftTypeInfo {
    /// Type ID.
    pub id: AircraftTypeId,
    /// Short code, e.g. `A20N`.
    pub type_code: String,
    /// Display name: the real manufacturer and model.
    pub name: String,
    /// Family; each extra family in a fleet adds fixed cost.
    pub family: String,
    /// Seats in the standard layout.
    pub seats: u32,
    /// Range. Unit: km.
    pub range_km: u32,
    /// Cruise speed. Unit: km/h.
    pub cruise_kmh: u32,
    /// Minimum turnaround time. Unit: minutes.
    pub min_turnaround_minutes: u32,
    /// New price. Unit: cents.
    pub list_price_cents: i64,
    /// Dry-lease rent. Unit: cents per month.
    pub dry_lease_cents_per_month: i64,
    /// Deposit paid when ordering one new. Unit: cents.
    pub purchase_deposit_cents: i64,
    /// Whether the type can be ordered or leased new.
    pub in_production: bool,
    /// Used aircraft on the market, youngest first; empty if none.
    pub used_offers: Vec<UsedOffer>,
}

/// Price and rent of a used aircraft of one age.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct UsedOffer {
    /// Age of the airframe. Unit: years.
    pub age_years: u32,
    /// Purchase price (its book value at that age). Unit: cents.
    pub price_cents: i64,
    /// Deposit due when signing the purchase. Unit: cents.
    pub deposit_cents: i64,
    /// Dry-lease rent. Unit: cents per month.
    pub dry_lease_cents_per_month: i64,
}

/// Contract terms for leasing and buying aircraft, from the rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FleetTerms {
    /// Turns from signing a dry lease to delivery.
    pub dry_lease_delivery_turns: u32,
    /// Shortest dry-lease term. Unit: turns.
    pub dry_lease_min_term_turns: u32,
    /// Turns from ordering a new aircraft to delivery.
    pub purchase_delivery_turns: u32,
    /// Turns from signing for a used aircraft to delivery.
    pub used_delivery_turns: u32,
    /// Deposit paid when ordering. Unit: basis points of the list price.
    pub purchase_deposit_bp: u32,
    /// Discount on book value when selling. Unit: basis points.
    pub resale_discount_bp: u32,
    /// Early lease return penalty. Unit: basis points of the rent still owed.
    pub early_return_penalty_bp: u32,
}

/// Aircraft types and contract terms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AircraftCatalog {
    /// All types, in ID order.
    pub aircraft_types: Vec<AircraftTypeInfo>,
    /// Lease and purchase terms.
    pub terms: FleetTerms,
}

fn to_bp(fraction: f64) -> u32 {
    (fraction * 10000.0).round().max(0.0) as u32
}

/// Lists the aircraft types and the contract terms.
pub fn aircraft_catalog(data: &GameData) -> AircraftCatalog {
    let fleet = &data.rules.fleet;
    AircraftCatalog {
        aircraft_types: data
            .aircraft_types
            .iter()
            .map(|t| AircraftTypeInfo {
                id: t.id,
                type_code: t.type_code.clone(),
                name: t.name.clone(),
                family: t.family.clone(),
                seats: t.seats_standard,
                range_km: t.range_km,
                cruise_kmh: t.cruise_kmh,
                min_turnaround_minutes: t.min_turnaround_minutes,
                list_price_cents: t.list_price_cents,
                dry_lease_cents_per_month: t.dry_lease_cents_per_month,
                purchase_deposit_cents: purchase_deposit_cents(t.list_price_cents, data),
                in_production: t.in_production,
                used_offers: {
                    let (min_years, max_years) = used_age_range(t, data);
                    (min_years..=max_years)
                        .map(|age_years| {
                            let price_cents = book_value_at_age_cents(t, age_years * 12, &data.rules);
                            UsedOffer {
                                age_years,
                                price_cents,
                                deposit_cents: purchase_deposit_cents(price_cents, data),
                                dry_lease_cents_per_month: lease_rent_at_age_cents(t, age_years * 12, &data.rules),
                            }
                        })
                        .collect()
                },
            })
            .collect(),
        terms: FleetTerms {
            dry_lease_delivery_turns: fleet.dry_lease_delivery_turns,
            dry_lease_min_term_turns: fleet.dry_lease_min_term_turns,
            purchase_delivery_turns: fleet.purchase_delivery_turns,
            used_delivery_turns: fleet.used_delivery_turns,
            purchase_deposit_bp: to_bp(fleet.purchase_deposit_share),
            resale_discount_bp: to_bp(fleet.resale_discount),
            early_return_penalty_bp: to_bp(fleet.early_return_penalty_share),
        },
    }
}

/// Totals of a ledger, so the UI does not add up categories itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct LedgerTotals {
    /// All revenue. Unit: cents.
    pub revenue_cents: i64,
    /// All costs, including non-cash ones. Unit: cents.
    pub costs_cents: i64,
    /// Revenue minus costs. Unit: cents.
    pub profit_cents: i64,
    /// Revenue minus cash costs. Unit: cents.
    pub cash_flow_cents: i64,
}

impl From<&Ledger> for LedgerTotals {
    fn from(ledger: &Ledger) -> LedgerTotals {
        LedgerTotals {
            revenue_cents: ledger.revenue(),
            costs_cents: ledger.costs(),
            profit_cents: ledger.profit(),
            cash_flow_cents: ledger.cash_flow(),
        }
    }
}

/// The player's company at a glance: the header and the finance screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CompanyOverview {
    /// The month the next turn simulates.
    pub date: GameDate,
    /// The airline.
    pub airline: AirlineId,
    /// Display name.
    pub name: String,
    /// Home base airport.
    pub home_base: AirportId,
    /// Cash after the queued commands. Unit: cents.
    pub cash_cents: i64,
    /// Costs the queued commands will book when the turn ends (route launch
    /// marketing, lease return penalties). Unit: cents.
    pub pending_charges_cents: i64,
    /// Debt. Unit: cents.
    pub debt_cents: i64,
    /// Most debt the airline may carry. Unit: cents.
    pub credit_limit_cents: i64,
    /// Interest rate on debt. Unit: basis points per year.
    pub interest_bp_per_year: u32,
    /// Service preset given to new routes, by route class.
    pub service_defaults: ServiceDefaults,
    /// Distance limits of the route classes. Unit: km.
    pub regional_max_km: u32,
    /// Longest continental route; longer routes are long haul. Unit: km.
    pub continental_max_km: u32,
    /// Last month's service score, 0..=1000.
    pub service_score: u16,
    /// Brand score, 0..=1000.
    pub brand_score: u16,
    /// Open routes.
    pub open_routes: u32,
    /// Aircraft that can fly this month.
    pub active_aircraft: u32,
    /// Aircraft ordered or leased but not yet delivered.
    pub aircraft_on_order: u32,
    /// Consecutive months that ended with negative cash.
    pub negative_cash_turns: u8,
    /// Months with negative cash that lead to bankruptcy (if enabled).
    pub bankruptcy_after_negative_turns: u8,
    /// Whether bankruptcy is enabled in this game.
    pub bankruptcy_enabled: bool,
    /// Whether the airline has gone bankrupt.
    pub bankrupt: bool,
}

/// Builds the company overview.
///
/// # Arguments
/// * `world` - The world with the queued commands applied (the preview).
/// * `pending_charges_cents` - Costs of the queued commands, booked at turn end.
///
/// Returns `None` if the airline does not exist.
pub fn company_overview(
    world: &World,
    data: &GameData,
    airline: AirlineId,
    pending_charges_cents: i64,
) -> Option<CompanyOverview> {
    let a = world.airline(airline)?;
    let turn = world.date.turn_index();
    let fleet = world.aircraft.iter().filter(|x| x.airline == airline);
    let (mut active, mut on_order) = (0, 0);
    for aircraft in fleet {
        match aircraft.status {
            AircraftStatus::Gone => {}
            _ if aircraft.is_available_at(turn) => active += 1,
            _ => on_order += 1,
        }
    }
    Some(CompanyOverview {
        date: world.date,
        airline,
        name: a.name.clone(),
        home_base: a.home_base,
        cash_cents: a.cash_cents,
        pending_charges_cents,
        debt_cents: a.debt_cents,
        credit_limit_cents: credit_limit_cents(world, data, airline),
        interest_bp_per_year: to_bp(data.rules.finance.debt_interest_per_year),
        service_defaults: a.service_defaults,
        regional_max_km: data.rules.service.route_class.regional_max_km,
        continental_max_km: data.rules.service.route_class.continental_max_km,
        service_score: a.service_score,
        brand_score: a.brand_score,
        open_routes: world.open_routes(airline).count() as u32,
        active_aircraft: active,
        aircraft_on_order: on_order,
        negative_cash_turns: a.negative_cash_turns,
        bankruptcy_after_negative_turns: data.rules.finance.bankruptcy_after_negative_turns,
        bankruptcy_enabled: world.settings.bankruptcy_enabled,
        bankrupt: a.bankrupt,
    })
}

/// Last month's results of one route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RouteMonth {
    /// The month.
    pub date: GameDate,
    /// Passengers, seats, load factor, revenue and profit.
    pub outlook: RouteOutlook,
    /// Market demand, both directions, all carriers. Unit: passengers per month.
    pub market_demand: u32,
    /// Passengers who chose this route before capacity limits, both directions.
    pub route_demand: u32,
    /// Departures, both directions.
    pub departures: u32,
    /// Passengers denied boarding.
    pub denied_boardings: u32,
    /// Average ticket revenue per passenger. Unit: cents.
    pub average_fare_cents: i64,
}

fn route_month(report: &TurnReport, route: RouteId) -> Option<RouteMonth> {
    let r = report.routes.iter().find(|r| r.route == route)?;
    let outlook = RouteOutlook::from_report(r);
    let tickets: i64 = r.directions.iter().map(|d| d.settlement.ticket_revenue_cents).sum();
    Some(RouteMonth {
        date: report.date,
        outlook,
        market_demand: r.directions.iter().map(|d| d.market_demand).sum(),
        route_demand: r.directions.iter().map(|d| d.route_demand).sum(),
        departures: r.directions.iter().map(|d| d.departures).sum(),
        denied_boardings: r.directions.iter().map(|d| d.settlement.denied).sum(),
        average_fare_cents: tickets.checked_div(i64::from(outlook.passengers)).unwrap_or(0),
    })
}

/// One row of the route list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RouteRow {
    /// Route ID.
    pub id: RouteId,
    /// First airport.
    pub origin: AirportId,
    /// Second airport.
    pub destination: AirportId,
    /// IATA code of the first airport.
    pub origin_code: String,
    /// IATA code of the second airport.
    pub destination_code: String,
    /// Great-circle distance. Unit: km.
    pub distance_km: u32,
    /// Aircraft type flying the route.
    pub aircraft_type: AircraftTypeId,
    /// Its code.
    pub aircraft_type_code: String,
    /// Round trips per week the airline wants to fly.
    pub weekly_round_trips: u16,
    /// Round trips per week the current plan fits onto aircraft.
    pub scheduled_round_trips: u16,
    /// Economy base fare. Unit: cents.
    pub base_fare_cents: i64,
    /// Service preset of the route.
    pub service_preset: ServicePreset,
    /// Class of the route by distance.
    pub route_class: RouteClass,
    /// Whether the route is still ramping up (opened during the game and
    /// flown for fewer months than the ramp-up lasts).
    pub is_ramping_up: bool,
    /// Last month's results, if it flew last month.
    pub last_month: Option<RouteMonth>,
}

fn scheduled_round_trips(world: &World, data: &GameData, airline: AirlineId) -> Vec<(RouteId, u16)> {
    let plan = plan_airline(world, data, airline);
    let mut weekly: Vec<(RouteId, u16)> = Vec::new();
    let manual = world
        .available_aircraft(airline)
        .filter(|a| a.rotation_mode == RotationMode::Manual)
        .flat_map(|a| a.rotation.iter().copied());
    let auto = plan.rotations.values().flat_map(|legs| legs.iter().copied());
    for leg in manual.chain(auto).filter(|l| l.direction == Direction::Out) {
        match weekly.iter_mut().find(|(r, _)| *r == leg.route) {
            Some((_, n)) => *n += 1,
            None => weekly.push((leg.route, 1)),
        }
    }
    weekly
}

fn route_row(route: &Route, data: &GameData, scheduled: &[(RouteId, u16)], last: Option<&TurnReport>) -> RouteRow {
    let ramp_months = data.rules.demand.ramp_up.len() as u32;
    RouteRow {
        id: route.id,
        origin: route.origin,
        destination: route.destination,
        origin_code: data.airport(route.origin).iata_code.clone(),
        destination_code: data.airport(route.destination).iata_code.clone(),
        distance_km: route.distance_km,
        aircraft_type: route.aircraft_type,
        aircraft_type_code: data.aircraft_type(route.aircraft_type).type_code.clone(),
        weekly_round_trips: route.weekly_round_trips,
        service_preset: route.service_preset,
        route_class: RouteClass::of(route.distance_km, &data.rules.service.route_class),
        scheduled_round_trips: scheduled.iter().find(|(r, _)| *r == route.id).map_or(0, |&(_, n)| n),
        base_fare_cents: route.base_fare_cents,
        is_ramping_up: !route.established && route.months_operated < ramp_months,
        last_month: last.and_then(|report| route_month(report, route.id)),
    }
}

/// Lists an airline's open routes, in ID order.
///
/// # Arguments
/// * `world` - The preview world (queued commands applied).
/// * `last` - Last month's report, for the results columns.
pub fn route_list(world: &World, data: &GameData, airline: AirlineId, last: Option<&TurnReport>) -> Vec<RouteRow> {
    let scheduled = scheduled_round_trips(world, data, airline);
    world
        .open_routes(airline)
        .map(|r| route_row(r, data, &scheduled, last))
        .collect()
}

/// Everything the route detail screen shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RouteDetail {
    /// The list row.
    pub row: RouteRow,
    /// Suggested base fare for the distance. Unit: cents.
    pub suggested_fare_cents: i64,
    /// Lowest allowed base fare. Unit: cents.
    pub min_fare_cents: i64,
    /// Highest allowed base fare. Unit: cents.
    pub max_fare_cents: i64,
    /// Price of each fare bucket at the current base fare, cheapest first. Unit: cents.
    pub bucket_fares_cents: [i64; 4],
    /// Seats protected for the top buckets. Unit: basis points.
    pub protection_bp: u16,
    /// Overbooking rate. Unit: basis points.
    pub overbooking_bp: u16,
    /// Highest allowed overbooking rate. Unit: basis points.
    pub max_overbooking_bp: u16,
    /// Block time of one leg with the current type. Unit: minutes.
    pub block_minutes: u32,
    /// Types whose range covers the route, in ID order.
    pub eligible_types: Vec<AircraftTypeId>,
    /// Results of every month the route flew, oldest first.
    pub history: Vec<RouteMonth>,
}

/// Builds the detail view of one open route of `airline`.
///
/// Returns `None` if the route does not exist, is closed or belongs to another airline.
pub fn route_detail(
    world: &World,
    data: &GameData,
    airline: AirlineId,
    route: RouteId,
    reports: &[TurnReport],
) -> Option<RouteDetail> {
    let r = world.route(route).filter(|r| r.is_open && r.airline == airline)?;
    let scheduled = scheduled_round_trips(world, data, airline);
    let (suggested, min, max) = fare_band(r.distance_km, data);
    Some(RouteDetail {
        row: route_row(r, data, &scheduled, reports.last()),
        suggested_fare_cents: suggested,
        min_fare_cents: min,
        max_fare_cents: max,
        bucket_fares_cents: data
            .rules
            .fares
            .ladder
            .map(|m| (r.base_fare_cents as f64 * m).round() as i64),
        protection_bp: r.protection_bp,
        overbooking_bp: r.overbooking_bp,
        max_overbooking_bp: data.rules.booking.max_overbooking_bp,
        block_minutes: block_minutes(
            r.distance_km,
            data.aircraft_type(r.aircraft_type),
            data.rules.ops.taxi_minutes,
        ),
        eligible_types: data
            .aircraft_types
            .iter()
            .filter(|t| t.range_km >= r.distance_km)
            .map(|t| t.id)
            .collect(),
        history: reports.iter().filter_map(|report| route_month(report, route)).collect(),
    })
}

/// How an aircraft is held, for display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OwnershipView {
    /// Owned outright.
    Owned {
        /// Book value. Unit: cents.
        book_value_cents: i64,
    },
    /// Dry-leased.
    DryLease {
        /// Rent. Unit: cents per month.
        rent_cents_per_month: i64,
        /// Last month of the lease.
        lease_end: GameDate,
    },
}

/// One aircraft of the fleet screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FleetRow {
    /// Aircraft ID.
    pub id: AircraftId,
    /// Type.
    pub aircraft_type: AircraftTypeId,
    /// Type code.
    pub aircraft_type_code: String,
    /// Owned or leased.
    pub ownership: OwnershipView,
    /// First month the aircraft can fly; `None` once delivered.
    pub delivery: Option<GameDate>,
    /// Balance due on delivery. Unit: cents.
    pub balance_due_cents: i64,
    /// Age. Unit: months.
    pub age_months: u32,
    /// Who plans the rotation.
    pub rotation_mode: RotationMode,
    /// Legs flown per week in the current plan.
    pub weekly_legs: u32,
    /// Block time per week in the current plan. Unit: minutes.
    pub weekly_block_minutes: u32,
    /// Penalty for returning it now, if it is a delivered leased aircraft. Unit: cents.
    pub return_penalty_cents: Option<i64>,
    /// Cash from selling it now, if it is a delivered owned aircraft. Unit: cents.
    pub sale_proceeds_cents: Option<i64>,
}

/// Lists an airline's aircraft that have not left the fleet, in ID order.
///
/// # Arguments
/// * `world` - The preview world (queued commands applied).
pub fn fleet(world: &World, data: &GameData, airline: AirlineId) -> Vec<FleetRow> {
    let turn = world.date.turn_index();
    let plan = plan_airline(world, data, airline);
    world
        .aircraft
        .iter()
        .filter(|a| a.airline == airline && a.status != AircraftStatus::Gone)
        .map(|a| {
            let legs = match a.rotation_mode {
                RotationMode::Manual => a.rotation.as_slice(),
                RotationMode::Auto => plan.rotations.get(&a.id).map_or(&[][..], Vec::as_slice),
            };
            let weekly_block_minutes = legs
                .iter()
                .filter_map(|l| world.route(l.route))
                .map(|r| {
                    block_minutes(
                        r.distance_km,
                        data.aircraft_type(r.aircraft_type),
                        data.rules.ops.taxi_minutes,
                    )
                })
                .sum();
            let (delivery, balance_due_cents) = match a.status {
                AircraftStatus::OnOrder {
                    delivery_turn,
                    balance_due_cents,
                } if delivery_turn > turn => (Some(GameDate::from_turn_index(delivery_turn)), balance_due_cents),
                _ => (None, 0),
            };
            let delivered = a.status == AircraftStatus::Active;
            let (ownership, return_penalty_cents, sale_proceeds_cents) = match a.ownership {
                Ownership::Owned { book_value_cents } => (
                    OwnershipView::Owned { book_value_cents },
                    None,
                    delivered.then(|| sale_proceeds_cents(book_value_cents, data)),
                ),
                Ownership::DryLease {
                    rent_cents_per_month,
                    lease_end_turn,
                } => {
                    let months_left = i64::from(lease_end_turn.saturating_sub(turn));
                    let penalty = (months_left as f64
                        * rent_cents_per_month as f64
                        * data.rules.fleet.early_return_penalty_share)
                        .round() as i64;
                    (
                        OwnershipView::DryLease {
                            rent_cents_per_month,
                            lease_end: GameDate::from_turn_index(lease_end_turn),
                        },
                        delivered.then_some(penalty),
                        None,
                    )
                }
            };
            FleetRow {
                id: a.id,
                aircraft_type: a.aircraft_type,
                aircraft_type_code: data.aircraft_type(a.aircraft_type).type_code.clone(),
                ownership,
                delivery,
                balance_due_cents,
                age_months: a.age_months,
                rotation_mode: a.rotation_mode,
                weekly_legs: legs.len() as u32,
                weekly_block_minutes,
                return_penalty_cents,
                sale_proceeds_cents,
            }
        })
        .collect()
}

/// One leg on the schedule timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TimelineLeg {
    /// Route flown.
    pub route: RouteId,
    /// Which way.
    pub direction: Direction,
    /// Departure. Unit: minutes from Monday 00:00 UTC.
    pub departure_minute: u32,
    /// Arrival. Unit: minutes from Monday 00:00 UTC; may pass the end of the
    /// week (10080) for a leg that lands on the next Monday.
    pub arrival_minute: u32,
    /// IATA code of the departure airport.
    pub from_code: String,
    /// IATA code of the arrival airport.
    pub to_code: String,
}

/// One aircraft row of the schedule screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AircraftTimeline {
    /// The aircraft.
    pub aircraft: AircraftId,
    /// Its type code.
    pub aircraft_type_code: String,
    /// Who plans the rotation.
    pub rotation_mode: RotationMode,
    /// Legs in departure order.
    pub legs: Vec<TimelineLeg>,
    /// Block time per week. Unit: minutes.
    pub weekly_block_minutes: u32,
    /// Average block time per day. Unit: minutes.
    pub utilization_minutes_per_day: u32,
}

/// Round trips the plan could not place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct UnscheduledTrips {
    /// The route.
    pub route: RouteId,
    /// Round trips per week left out.
    pub round_trips: u32,
}

/// The weekly schedule of an airline's aircraft that can fly this month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ScheduleView {
    /// One row per aircraft, in ID order.
    pub aircraft: Vec<AircraftTimeline>,
    /// Round trips no aircraft could fly, by route.
    pub unscheduled: Vec<UnscheduledTrips>,
}

/// Builds the schedule timeline: manual rotations as set, automatic ones as
/// the planner will build them this month.
///
/// # Arguments
/// * `world` - The preview world (queued commands applied).
pub fn schedule(world: &World, data: &GameData, airline: AirlineId) -> ScheduleView {
    let plan = plan_airline(world, data, airline);
    let taxi = data.rules.ops.taxi_minutes;
    let aircraft = world
        .available_aircraft(airline)
        .map(|a| {
            let legs = match a.rotation_mode {
                RotationMode::Manual => a.rotation.clone(),
                RotationMode::Auto => plan.rotations.get(&a.id).cloned().unwrap_or_default(),
            };
            let legs: Vec<TimelineLeg> = legs
                .iter()
                .filter_map(|leg| {
                    let route = world.route(leg.route)?;
                    let (from, to) = leg_airports(route, leg.direction);
                    let block = block_minutes(route.distance_km, data.aircraft_type(route.aircraft_type), taxi);
                    Some(TimelineLeg {
                        route: leg.route,
                        direction: leg.direction,
                        departure_minute: u32::from(leg.departure_minute),
                        arrival_minute: u32::from(leg.departure_minute) + block,
                        from_code: data.airport(from).iata_code.clone(),
                        to_code: data.airport(to).iata_code.clone(),
                    })
                })
                .collect();
            let weekly_block_minutes: u32 = legs.iter().map(|l| l.arrival_minute - l.departure_minute).sum();
            AircraftTimeline {
                aircraft: a.id,
                aircraft_type_code: data.aircraft_type(a.aircraft_type).type_code.clone(),
                rotation_mode: a.rotation_mode,
                legs,
                weekly_block_minutes,
                utilization_minutes_per_day: weekly_block_minutes * 1440 / MINUTES_PER_WEEK as u32,
            }
        })
        .collect();
    ScheduleView {
        aircraft,
        unscheduled: plan
            .unscheduled
            .into_iter()
            .map(|(route, round_trips)| UnscheduledTrips { route, round_trips })
            .collect(),
    }
}

/// How well an aircraft type suits a city pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TypeFit {
    /// The type.
    pub aircraft_type: AircraftTypeId,
    /// Whether the distance is within its range.
    pub in_range: bool,
    /// Block time of one leg. Unit: minutes.
    pub block_minutes: u32,
    /// Round trips one aircraft can fly per week, placed back to back
    /// within the curfew ([`weekly_round_trip_capacity`]); the planner
    /// decides the real number.
    ///
    /// [`weekly_round_trip_capacity`]: crate::schedule::weekly_round_trip_capacity
    pub round_trips_per_aircraft_per_week: u32,
}

/// What the player sees after picking two airports on the map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct MarketInfo {
    /// First airport.
    pub origin: AirportId,
    /// Second airport.
    pub destination: AirportId,
    /// IATA code of the first airport.
    pub origin_code: String,
    /// IATA code of the second airport.
    pub destination_code: String,
    /// City served by the first airport.
    pub origin_city_name: Option<String>,
    /// City served by the second airport.
    pub destination_city_name: Option<String>,
    /// Great-circle distance. Unit: km.
    pub distance_km: u32,
    /// Why no route can be opened between the airports, if one cannot.
    pub problem: Option<CommandError>,
    /// Expected demand this month from the first city to the second, all
    /// carriers, at the suggested fare. Unit: passengers per month.
    pub demand_out: u32,
    /// The same in the other direction.
    pub demand_back: u32,
    /// Share of `demand_out + demand_back` that is business travel. Unit: basis points.
    pub business_share_bp: u32,
    /// Suggested base fare. Unit: cents.
    pub suggested_fare_cents: i64,
    /// Lowest allowed base fare. Unit: cents.
    pub min_fare_cents: i64,
    /// Highest allowed base fare. Unit: cents.
    pub max_fare_cents: i64,
    /// The airline's open route between the airports, if it already flies it.
    pub existing_route: Option<RouteId>,
    /// Class of a route between the airports.
    pub route_class: RouteClass,
    /// The airline's default service preset for that class.
    pub default_service_preset: ServicePreset,
    /// Every aircraft type, in ID order.
    pub types: Vec<TypeFit>,
}

/// Describes the market between two airports for the route planner.
///
/// # Arguments
/// * `world` - The preview world (queued commands applied).
/// * `origin`, `destination` - The two airports; must exist.
///
/// Returns `None` if either airport does not exist.
pub fn market_info(
    world: &World,
    data: &GameData,
    airline: AirlineId,
    origin: AirportId,
    destination: AirportId,
) -> Option<MarketInfo> {
    if origin.index() >= data.airports.len() || destination.index() >= data.airports.len() {
        return None;
    }
    let (oa, da) = (data.airport(origin), data.airport(destination));
    let distance_km = great_circle_km(oa.position, da.position).round() as u32;
    let (oc, dc) = (
        data.airport_city[origin.index()],
        data.airport_city[destination.index()],
    );
    let markets = match (oc, dc) {
        (None, _) => Err(CommandError::AirportWithoutCity(origin)),
        (_, None) => Err(CommandError::AirportWithoutCity(destination)),
        (Some(o), Some(d)) if o == d => Err(CommandError::SameCity),
        (Some(o), Some(d)) => match (data.market_id(o, d), data.market_id(d, o)) {
            (Some(out), Some(back)) => Ok((out, back)),
            _ => Err(CommandError::NotAMarket),
        },
    };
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
    let demand = |id| {
        let m = data.market(id);
        monthly_demand(
            m,
            data.city(m.origin),
            data.city(m.destination),
            reference,
            &conditions,
            &data.rules,
        )
    };
    let (out, back) = match markets {
        Ok((out, back)) => (demand(out), demand(back)),
        Err(_) => (SegmentDemand::default(), SegmentDemand::default()),
    };
    let total = out.total() + back.total();
    let (suggested, min, max) = fare_band(distance_km, data);
    let ops = &data.rules.ops;
    let existing_route = world
        .open_routes(airline)
        .find(|r| {
            (r.origin, r.destination) == (origin, destination) || (r.origin, r.destination) == (destination, origin)
        })
        .map(|r| r.id);
    let route_class = RouteClass::of(distance_km, &data.rules.service.route_class);
    let default_service_preset = world
        .airline(airline)
        .map_or_else(ServicePreset::default, |a| a.service_defaults.preset(route_class));
    let problem = match (&markets, existing_route) {
        (Err(e), _) => Some(e.clone()),
        (Ok(_), Some(id)) => Some(CommandError::DuplicateRoute(id)),
        (Ok(_), None) => None,
    };
    Some(MarketInfo {
        origin,
        destination,
        origin_code: oa.iata_code.clone(),
        destination_code: da.iata_code.clone(),
        origin_city_name: oc.map(|c| data.city(c).name.clone()),
        destination_city_name: dc.map(|c| data.city(c).name.clone()),
        distance_km,
        problem,
        demand_out: out.total().round() as u32,
        demand_back: back.total().round() as u32,
        business_share_bp: if total > 0.0 {
            ((out.business + back.business) / total * 10000.0).round() as u32
        } else {
            0
        },
        suggested_fare_cents: suggested,
        min_fare_cents: min,
        max_fare_cents: max,
        existing_route,
        route_class,
        default_service_preset,
        types: data
            .aircraft_types
            .iter()
            .map(|t| {
                let block = block_minutes(distance_km, t, ops.taxi_minutes);
                TypeFit {
                    aircraft_type: t.id,
                    in_range: t.range_km >= distance_km,
                    block_minutes: block,
                    round_trips_per_aircraft_per_week: weekly_round_trip_capacity(block, t.min_turnaround_minutes, ops),
                }
            })
            .collect(),
    })
}

/// One route's line in the monthly report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ReportRoute {
    /// The route.
    pub route: RouteId,
    /// IATA code of the first airport.
    pub origin_code: String,
    /// IATA code of the second airport.
    pub destination_code: String,
    /// The month's results.
    pub month: RouteMonth,
}

/// The monthly report screen of one airline.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct MonthlyReport {
    /// The month.
    pub date: GameDate,
    /// Revenue and cost categories.
    pub ledger: Ledger,
    /// Revenue, costs, profit and operating cash flow.
    pub totals: LedgerTotals,
    /// Cash at the end of the month. Unit: cents.
    pub cash_cents: i64,
    /// Debt at the end of the month. Unit: cents.
    pub debt_cents: i64,
    /// Borrowing minus repayments. Unit: cents.
    pub net_borrowing_cents: i64,
    /// Paid for aircraft. Unit: cents.
    pub aircraft_purchases_cents: i64,
    /// Received from aircraft sales. Unit: cents.
    pub aircraft_sales_cents: i64,
    /// Passengers flown.
    pub passengers: u32,
    /// Departures flown.
    pub departures: u32,
    /// Load factor. Unit: basis points.
    pub load_factor_bp: u32,
    /// Passengers denied boarding.
    pub denied_boardings: u32,
    /// Aircraft available.
    pub active_aircraft: u32,
    /// Block time per aircraft per day. Unit: minutes.
    pub utilization_minutes_per_day: u32,
    /// Service score after the month, 0..=1000.
    pub service_score: u16,
    /// Brand score after the month, 0..=1000.
    pub brand_score: u16,
    /// Business-cycle index of the month.
    pub business_index: f64,
    /// Fuel price index of the month.
    pub fuel_index: f64,
    /// The airline's routes, most profitable first (ties by route ID).
    pub routes: Vec<ReportRoute>,
    /// Events that concern the airline or its routes and aircraft.
    pub events: Vec<TurnEvent>,
}

/// Builds the monthly report of `airline` from a turn report.
///
/// Returns `None` if the airline is not in the report.
pub fn monthly_report(
    world: &World,
    data: &GameData,
    airline: AirlineId,
    report: &TurnReport,
) -> Option<MonthlyReport> {
    let a = report.airlines.iter().find(|a| a.airline == airline)?;
    let mut routes: Vec<ReportRoute> = report
        .routes
        .iter()
        .filter(|r| r.airline == airline)
        .filter_map(|r| {
            Some(ReportRoute {
                route: r.route,
                origin_code: data.airport(r.origin).iata_code.clone(),
                destination_code: data.airport(r.destination).iata_code.clone(),
                month: route_month(report, r.route)?,
            })
        })
        .collect();
    routes.sort_by(|x, y| {
        y.month
            .outlook
            .profit_cents
            .cmp(&x.month.outlook.profit_cents)
            .then(x.route.cmp(&y.route))
    });
    let owns_aircraft = |id: AircraftId| world.aircraft.get(id.index()).is_some_and(|x| x.airline == airline);
    let owns_route = |id: RouteId| world.route(id).is_some_and(|r| r.airline == airline);
    let events = report
        .events
        .iter()
        .filter(|e| match e {
            TurnEvent::AircraftDelivered { aircraft }
            | TurnEvent::PurchaseBalancePaid { aircraft, .. }
            | TurnEvent::LeaseExtended { aircraft, .. }
            | TurnEvent::RotationReset { aircraft } => owns_aircraft(*aircraft),
            TurnEvent::TripsNotScheduled { route, .. } => owns_route(*route),
            TurnEvent::NegativeCash { airline: x, .. } | TurnEvent::Bankrupt { airline: x } => *x == airline,
        })
        .cloned()
        .collect();
    Some(MonthlyReport {
        date: report.date,
        ledger: a.ledger,
        totals: LedgerTotals::from(&a.ledger),
        cash_cents: a.cash_cents,
        debt_cents: a.debt_cents,
        net_borrowing_cents: a.net_borrowing_cents,
        aircraft_purchases_cents: a.aircraft_purchases_cents,
        aircraft_sales_cents: a.aircraft_sales_cents,
        passengers: a.passengers,
        departures: a.departures,
        load_factor_bp: a.load_factor_bp,
        denied_boardings: a.denied_boardings,
        active_aircraft: a.active_aircraft,
        utilization_minutes_per_day: a.utilization_minutes_per_day,
        service_score: a.service_score,
        brand_score: a.brand_score,
        business_index: report.business_index,
        fuel_index: report.fuel_index,
        routes,
        events,
    })
}

/// One month of the history charts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct HistoryPoint {
    /// The month.
    pub date: GameDate,
    /// Revenue, costs, profit and operating cash flow.
    pub totals: LedgerTotals,
    /// Cash at the end of the month. Unit: cents.
    pub cash_cents: i64,
    /// Debt at the end of the month. Unit: cents.
    pub debt_cents: i64,
    /// Passengers flown.
    pub passengers: u32,
    /// Load factor. Unit: basis points.
    pub load_factor_bp: u32,
}

/// The airline's results month by month, oldest first.
pub fn history(reports: &[TurnReport], airline: AirlineId) -> Vec<HistoryPoint> {
    reports
        .iter()
        .filter_map(|report| {
            let a = report.airlines.iter().find(|a| a.airline == airline)?;
            Some(HistoryPoint {
                date: report.date,
                totals: LedgerTotals::from(&a.ledger),
                cash_cents: a.cash_cents,
                debt_cents: a.debt_cents,
                passengers: a.passengers,
                load_factor_bp: a.load_factor_bp,
            })
        })
        .collect()
}
