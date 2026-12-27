//! Read-only queries for the game screens.
//!
//! Every screen of the UI (company overview, route list and detail, fleet,
//! schedule, route planner, monthly report) reads one of the views built
//! here. They contain display data and numbers the core has already
//! computed, so the UI never has to apply a game rule itself. All views are
//! serialised in camelCase and mirrored to TypeScript by `ts-rs`.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::aircraft_type::{AircraftType, Body};
use crate::airport::AirportSize;
use crate::cabin::{
    AircraftConfig, CabinClass, CabinError, CabinLayout, LayoutPreset, Legroom, Retrofits, check_layout,
    fuel_burn_factor, pitch_in, preset_layout, range_km, retrofit_monthly_cents, retrofit_price_cents,
    seating_length_in, seats, suggested_preset, total_seats, used_length_in,
};
use crate::calendar::GameDate;
use crate::command::{
    CommandError, aircraft_fare_factor_band, config_range_km, credit_limit_cents, fare_level_band, longest_market_km,
    market_base_fare_cents, modification_price_cents, premium_fares_cents, purchase_deposit_cents, route_geometry,
    sale_proceeds_cents, suggested_fare_cents,
};
use crate::demand::{SegmentDemand, current_conditions, monthly_demand};
use crate::estimate::RouteOutlook;
use crate::finance::Ledger;
use crate::game_data::GameData;
use crate::geo::great_circle_km;
use crate::ids::{AircraftId, AircraftTypeId, AirlineId, AirportId, CityId, MarketId, RouteId, ServicePresetId};
use crate::importance::AirportTier;
use crate::maintenance::{CheckKind, check_cost_cents, due_check, next_check, start_check};
use crate::outlook::{DemandOutlookMonth, demand_outlook};
use crate::report::{FareGroupReport, TurnEvent, TurnReport};
use crate::revenue::{DemandSeason, DiscountMode, TicketSales, discount_share, route_demand_factor, ticket_sales};
use crate::schedule::{
    Direction, MINUTES_PER_WEEK, RotationLeg, RotationMode, leg_round_trip_blocks, plan_airline, segment_block_minutes,
    spare_round_trips, weekly_round_trip_capacity,
};
use crate::world::{AircraftStatus, Ownership, Route, RouteClass, SeasonalTrips, ServiceDefaults, World};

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
    data.airports.iter().map(|a| airport_info(data, a)).collect()
}

/// Builds the list entry of one airport.
pub(crate) fn airport_info(data: &GameData, a: &crate::airport::Airport) -> AirportInfo {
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
}

/// A cabin layout preset applied to one type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PresetLayout {
    /// The preset.
    pub preset: LayoutPreset,
    /// The layout it gives the type.
    pub layout: CabinLayout,
    /// Seats per class (first, business, premium economy, economy).
    pub seats: [u32; 4],
    /// All seats.
    pub total_seats: u32,
}

/// One-off prices of each retrofit on one type. Unit: cents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RetrofitPrices {
    /// Fuel-efficient engines.
    pub efficient_engines_cents: i64,
    /// Long-range fuel tank.
    pub long_range_tank_cents: i64,
    /// Onboard internet.
    pub wifi_cents: i64,
}

/// An aircraft type as offered for purchase or lease.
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
    /// Manufacturer, which the aircraft market can be filtered by.
    pub manufacturer: String,
    /// Family; each extra family in a fleet adds fixed cost.
    pub family: String,
    /// Narrow or wide body.
    pub body: Body,
    /// Most seats any layout may have.
    pub seats_max: u32,
    /// Seats per row per class (first, business, premium economy, economy);
    /// 0 where the class cannot be fitted.
    pub abreast: [u32; 4],
    /// Length of cabin available for seat rows. Unit: inches.
    pub seating_length_in: u32,
    /// Seat pitch of first, business and premium economy (fixed), and of
    /// economy at standard legroom. Unit: inches.
    pub pitch_in: [u32; 4],
    /// Economy pitch at compact, standard and spacious legroom. Unit: inches.
    pub economy_pitch_in: [u32; 3],
    /// The six layout presets, business first, each from short to long haul.
    pub presets: Vec<PresetLayout>,
    /// The preset suggested for this type and the airline's service defaults.
    pub suggested_preset: LayoutPreset,
    /// Range without retrofits. Unit: km.
    pub range_km: u32,
    /// Cruise speed. Unit: km/h.
    pub cruise_kmh: u32,
    /// Minimum turnaround time. Unit: minutes.
    pub min_turnaround_minutes: u32,
    /// New price. Unit: cents.
    pub list_price_cents: i64,
    /// Lease rent of a new aircraft. Unit: cents per month.
    pub dry_lease_cents_per_month: i64,
    /// Deposit paid when ordering one new. Unit: cents.
    pub purchase_deposit_cents: i64,
    /// Whether the type can be ordered or leased new.
    pub in_production: bool,
    /// Cost of a C check. Unit: cents.
    pub c_check_cost_cents: i64,
    /// Cost of a D check. Unit: cents.
    pub d_check_cost_cents: i64,
    /// Retrofit prices on this type.
    pub retrofit_prices: RetrofitPrices,
}

/// Effects of the retrofits, from the rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RetrofitTerms {
    /// Turns an aircraft is out of service for a refit or retrofit.
    pub downtime_turns: u32,
    /// Fuel burn with efficient engines. Unit: basis points of the original.
    pub efficient_engines_fuel_bp: u32,
    /// Range with efficient engines. Unit: basis points of the original.
    pub efficient_engines_range_bp: u32,
    /// Fuel burn with the long-range tank. Unit: basis points of the original.
    pub long_range_tank_fuel_bp: u32,
    /// Range with the long-range tank. Unit: basis points of the original.
    pub long_range_tank_range_bp: u32,
    /// Monthly fee of onboard internet per aircraft. Unit: cents.
    pub wifi_monthly_cents: i64,
    /// Attractiveness bonus of onboard internet. Unit: basis points of quality.
    pub wifi_quality_bp: u32,
}

/// Contract terms for leasing and buying aircraft, from the rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FleetTerms {
    /// Turns from buying or leasing a new aircraft to delivery.
    pub new_delivery_turns: u32,
    /// Turns from leasing a used aircraft to delivery.
    pub used_lease_delivery_turns: u32,
    /// Shortest lease term. Unit: turns.
    pub dry_lease_min_term_turns: u32,
    /// Turns from buying a used aircraft to delivery.
    pub used_delivery_turns: u32,
    /// Deposit paid when buying. Unit: basis points of the price.
    pub purchase_deposit_bp: u32,
    /// Discount on book value when selling. Unit: basis points.
    pub resale_discount_bp: u32,
    /// Early lease return penalty. Unit: basis points of the rent still owed.
    pub early_return_penalty_bp: u32,
    /// Retrofit effects.
    pub retrofits: RetrofitTerms,
    /// Turns between C checks.
    pub c_check_interval_turns: u32,
    /// Turns an aircraft spends in a C check.
    pub c_check_downtime_turns: u32,
    /// Turns between D checks.
    pub d_check_interval_turns: u32,
    /// Turns an aircraft spends in a D check.
    pub d_check_downtime_turns: u32,
}

/// When an aircraft ordered now arrives and has its first checks, assuming no
/// time in storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct DeliveryDates {
    /// Month it is delivered.
    pub delivery: GameDate,
    /// Month its first C check starts.
    pub c_check: GameDate,
    /// Month its first D check starts.
    pub d_check: GameDate,
}

impl DeliveryDates {
    /// Dates of an aircraft delivered at `delivery_turn` whose first checks
    /// start the given number of turns later.
    pub fn new(delivery_turn: u32, c_check_in_turns: u32, d_check_in_turns: u32) -> Self {
        Self {
            delivery: GameDate::from_turn_index(delivery_turn),
            c_check: GameDate::from_turn_index(delivery_turn + c_check_in_turns),
            d_check: GameDate::from_turn_index(delivery_turn + d_check_in_turns),
        }
    }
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
    /// Dates of a new aircraft bought or leased now.
    pub new_dates: DeliveryDates,
}

fn to_bp(fraction: f64) -> u32 {
    (fraction * 10000.0).round().max(0.0) as u32
}

fn type_info(t: &AircraftType, defaults: &ServiceDefaults, data: &GameData) -> AircraftTypeInfo {
    let rules = &data.rules;
    let only = |efficient_engines, long_range_tank, wifi| {
        retrofit_price_cents(
            t,
            Retrofits {
                efficient_engines,
                long_range_tank,
                wifi,
            },
            rules,
        )
    };
    AircraftTypeInfo {
        id: t.id,
        type_code: t.type_code.clone(),
        name: t.name.clone(),
        manufacturer: t.manufacturer.clone(),
        family: t.family.clone(),
        body: t.body,
        seats_max: t.seats_max,
        abreast: CabinClass::ALL.map(|c| t.abreast(c)),
        seating_length_in: seating_length_in(t, rules),
        pitch_in: CabinClass::ALL.map(|c| pitch_in(t, c, Legroom::Standard, rules)),
        economy_pitch_in: [Legroom::Compact, Legroom::Standard, Legroom::Spacious]
            .map(|l| pitch_in(t, CabinClass::Economy, l, rules)),
        presets: LayoutPreset::ALL
            .iter()
            .map(|&preset| {
                let layout = preset_layout(t, preset, rules);
                PresetLayout {
                    preset,
                    layout,
                    seats: seats(t, &layout),
                    total_seats: total_seats(t, &layout),
                }
            })
            .collect(),
        suggested_preset: suggested_preset(t, defaults, rules),
        range_km: t.range_km,
        cruise_kmh: t.cruise_kmh,
        min_turnaround_minutes: t.min_turnaround_minutes,
        list_price_cents: t.list_price_cents,
        dry_lease_cents_per_month: t.dry_lease_cents_per_month,
        purchase_deposit_cents: purchase_deposit_cents(t.list_price_cents, data),
        in_production: t.in_production,
        c_check_cost_cents: check_cost_cents(t, CheckKind::C, &rules.maintenance),
        d_check_cost_cents: check_cost_cents(t, CheckKind::D, &rules.maintenance),
        retrofit_prices: RetrofitPrices {
            efficient_engines_cents: only(true, false, false),
            long_range_tank_cents: only(false, true, false),
            wifi_cents: only(false, false, true),
        },
    }
}

/// Lists the aircraft types and the contract terms.
///
/// # Arguments
/// * `defaults` - The airline's service defaults, which pick each type's
///   suggested layout preset.
/// * `turn` - The current turn, which the delivery dates count from.
pub fn aircraft_catalog(data: &GameData, defaults: &ServiceDefaults, turn: u32) -> AircraftCatalog {
    let fleet = &data.rules.fleet;
    let maintenance = &data.rules.maintenance;
    let r = &data.rules.retrofit;
    AircraftCatalog {
        aircraft_types: data
            .aircraft_types
            .iter()
            .map(|t| type_info(t, defaults, data))
            .collect(),
        terms: FleetTerms {
            new_delivery_turns: fleet.new_delivery_turns,
            used_lease_delivery_turns: fleet.used_lease_delivery_turns,
            dry_lease_min_term_turns: fleet.dry_lease_min_term_turns,
            used_delivery_turns: fleet.used_delivery_turns,
            purchase_deposit_bp: to_bp(fleet.purchase_deposit_share),
            resale_discount_bp: to_bp(fleet.resale_discount),
            early_return_penalty_bp: to_bp(fleet.early_return_penalty_share),
            retrofits: RetrofitTerms {
                downtime_turns: r.downtime_turns,
                efficient_engines_fuel_bp: to_bp(r.efficient_engines.fuel_burn_factor),
                efficient_engines_range_bp: to_bp(r.efficient_engines.range_factor),
                long_range_tank_fuel_bp: to_bp(r.long_range_tank.fuel_burn_factor),
                long_range_tank_range_bp: to_bp(r.long_range_tank.range_factor),
                wifi_monthly_cents: r.wifi.monthly_cents,
                wifi_quality_bp: to_bp(r.wifi.quality_bonus),
            },
            c_check_interval_turns: maintenance.c_check_interval_turns,
            c_check_downtime_turns: maintenance.c_check_downtime_turns,
            d_check_interval_turns: maintenance.d_check_interval_turns,
            d_check_downtime_turns: maintenance.d_check_downtime_turns,
        },
        new_dates: DeliveryDates::new(
            turn + fleet.new_delivery_turns,
            maintenance.c_check_interval_turns,
            maintenance.d_check_interval_turns,
        ),
    }
}

/// What a cabin layout and retrofits would give a type, for the cabin editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CabinPreview {
    /// The layout previewed: the one given, with economy refilled if asked.
    pub layout: CabinLayout,
    /// Seats per class (first, business, premium economy, economy).
    pub seats: [u32; 4],
    /// All seats.
    pub total_seats: u32,
    /// Cabin length the rows take. Unit: inches.
    pub used_length_in: u32,
    /// Cabin length available. Unit: inches.
    pub seating_length_in: u32,
    /// Why the layout does not fit, if it does not.
    pub problem: Option<CabinError>,
    /// Range with the retrofits. Unit: km.
    pub range_km: u32,
    /// Fuel burn with the retrofits. Unit: basis points of the original.
    pub fuel_burn_bp: u32,
    /// Price of the retrofits when fitted before delivery. Unit: cents.
    pub retrofit_price_cents: i64,
    /// Monthly fees of the retrofits per aircraft. Unit: cents.
    pub monthly_fee_cents: i64,
    /// Price of changing the given aircraft to this layout and retrofits,
    /// if an aircraft was given. Unit: cents.
    pub modification_price_cents: Option<i64>,
}

/// Previews a cabin layout and retrofits on a type, or on one aircraft.
///
/// # Arguments
/// * `fill_economy` - Replace the economy rows by as many as fit after the
///   premium cabins ([`crate::cabin::fill_economy`]), as the cabin editor does.
/// * `aircraft` - An aircraft to price the modification for; its type
///   replaces `aircraft_type`.
///
/// Returns `None` for an unknown type or aircraft.
pub fn cabin_preview(
    world: &World,
    data: &GameData,
    aircraft_type: AircraftTypeId,
    cabin: &CabinLayout,
    retrofits: Retrofits,
    fill_economy: bool,
    aircraft: Option<AircraftId>,
) -> Option<CabinPreview> {
    let rules = &data.rules;
    let existing = match aircraft {
        Some(id) => Some(world.aircraft.get(id.index())?),
        None => None,
    };
    let type_id = existing.map_or(aircraft_type, |a| a.aircraft_type);
    let t = data.aircraft_types.get(type_id.index())?;
    let mut layout = *cabin;
    if fill_economy {
        crate::cabin::fill_economy(t, &mut layout, rules);
    }
    let cabin = &layout;
    Some(CabinPreview {
        layout,
        seats: seats(t, cabin),
        total_seats: total_seats(t, cabin),
        used_length_in: used_length_in(t, cabin, rules),
        seating_length_in: seating_length_in(t, rules),
        problem: check_layout(t, cabin, rules).err(),
        range_km: range_km(t, retrofits, rules),
        fuel_burn_bp: to_bp(fuel_burn_factor(retrofits, rules)),
        retrofit_price_cents: retrofit_price_cents(t, retrofits, rules),
        monthly_fee_cents: retrofit_monthly_cents(retrofits, rules),
        modification_price_cents: existing.map(|a| modification_price_cents(t, a, cabin, retrofits, data)),
    })
}

/// An aircraft configuration as shown in lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ConfigView {
    /// The configuration.
    pub config: AircraftConfig,
    /// Code of its type.
    pub aircraft_type_code: String,
    /// Seats per class (first, business, premium economy, economy).
    pub seats: [u32; 4],
    /// All seats.
    pub total_seats: u32,
    /// Range with its retrofits. Unit: km.
    pub range_km: u32,
}

pub(crate) fn config_view(config: AircraftConfig, data: &GameData) -> ConfigView {
    let t = data.aircraft_type(config.aircraft_type);
    ConfigView {
        config,
        aircraft_type_code: t.type_code.clone(),
        seats: seats(t, &config.cabin),
        total_seats: total_seats(t, &config.cabin),
        range_km: config_range_km(&config, data),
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
    /// Delivered aircraft that cannot fly this month: in the hangar for a
    /// check, a cabin refit or a retrofit.
    pub aircraft_in_hangar: u32,
    /// Aircraft parked in storage (reactivating ones included).
    pub aircraft_stored: u32,
    /// Minutes the planner adds to every minimum turnaround.
    pub turnaround_buffer_minutes: u16,
    /// Largest turnaround buffer allowed. Unit: minutes.
    pub max_turnaround_buffer_minutes: u16,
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
    let (mut active, mut on_order, mut in_hangar, mut stored) = (0, 0, 0, 0);
    for aircraft in fleet {
        match aircraft.status {
            AircraftStatus::Gone => {}
            _ if aircraft.is_available_at(turn) => active += 1,
            AircraftStatus::OnOrder { delivery_turn, .. } if delivery_turn > turn => on_order += 1,
            AircraftStatus::Stored { .. } => stored += 1,
            _ => in_hangar += 1,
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
        aircraft_in_hangar: in_hangar,
        aircraft_stored: stored,
        turnaround_buffer_minutes: a.turnaround_buffer_minutes,
        max_turnaround_buffer_minutes: data.rules.operations.max_turnaround_buffer_minutes,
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
    /// Demand of every market the route serves, both directions, all
    /// carriers. Unit: passengers per month.
    pub market_demand: u32,
    /// Passengers who chose this route before capacity limits, all markets.
    pub route_demand: u32,
    /// Departures over all segments.
    pub departures: u32,
    /// Passengers denied boarding.
    pub denied_boardings: u32,
    /// Average ticket revenue per passenger. Unit: cents.
    pub average_fare_cents: i64,
    /// Share of the route's flights that departed on time. Unit: basis points.
    pub on_time_bp: u32,
    /// Flights cancelled.
    pub cancelled_flights: u32,
}

pub(crate) fn route_month(report: &TurnReport, route: RouteId) -> Option<RouteMonth> {
    let r = report.routes.iter().find(|r| r.route == route)?;
    let outlook = RouteOutlook::from_report(r);
    let tickets: i64 = r.markets.iter().map(|m| m.ticket_revenue_cents()).sum();
    Some(RouteMonth {
        date: report.date,
        outlook,
        market_demand: r.markets.iter().map(|m| m.market_demand).sum(),
        route_demand: r.markets.iter().map(|m| m.route_demand).sum(),
        departures: r.departures(),
        denied_boardings: r.denied(),
        average_fare_cents: tickets.checked_div(i64::from(outlook.passengers)).unwrap_or(0),
        on_time_bp: on_time_bp(r.flights_on_time, r.flights_scheduled),
        cancelled_flights: r.flights_cancelled,
    })
}

/// On-time flights over scheduled flights in basis points; 10000 when none
/// were scheduled (or the report predates delays).
fn on_time_bp(on_time: u32, scheduled: u32) -> u32 {
    (u64::from(on_time) * 10000)
        .checked_div(u64::from(scheduled))
        .map_or(10000, |v| v as u32)
}

/// One configuration flying a route.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AssignmentRow {
    /// The configuration.
    pub config: ConfigView,
    /// Round trips per week the airline wants it to fly.
    pub weekly_round_trips: u16,
    /// Round trips per week the current plan fits onto aircraft of it.
    pub scheduled_round_trips: u16,
    /// Summer and winter frequencies, for a seasonal schedule.
    pub seasonal: Option<SeasonalTrips>,
    /// Its fares as a share of the route's, if set. Unit: basis points.
    pub fare_factor_bp: Option<u16>,
}

/// One row of the route list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RouteRow {
    /// Route ID.
    pub id: RouteId,
    /// Airports in outbound order.
    pub stops: Vec<AirportId>,
    /// Their IATA codes.
    pub stop_codes: Vec<String>,
    /// Length of every leg, outbound. Unit: km.
    pub leg_km: Vec<u32>,
    /// Length flown one way over every leg. Unit: km.
    pub distance_km: u32,
    /// Configurations flying the route.
    pub assignments: Vec<AssignmentRow>,
    /// Round trips per week the airline wants to fly, all configurations.
    pub weekly_round_trips: u16,
    /// Round trips per week the current plan fits onto aircraft.
    pub scheduled_round_trips: u16,
    /// Fare level of each cabin class (first, business, premium economy,
    /// economy). Unit: basis points of the class's suggested fare.
    pub fare_levels_bp: [u16; 4],
    /// Service preset of the route.
    pub service_preset: ServicePresetId,
    /// Class of the route by its longest market.
    pub route_class: RouteClass,
    /// Whether the route is still ramping up (opened during the game and
    /// flown for fewer months than the ramp-up lasts).
    pub is_ramping_up: bool,
    /// Last month's results, if it flew last month.
    pub last_month: Option<RouteMonth>,
}

/// Every rotation the airline's aircraft fly this month, manual and planned.
pub(crate) fn current_rotations(
    world: &World,
    data: &GameData,
    airline: AirlineId,
) -> Vec<(AircraftId, Vec<RotationLeg>)> {
    let mut plan = plan_airline(world, data, airline);
    world
        .available_aircraft(airline)
        .map(|a| {
            let legs = match a.rotation_mode {
                RotationMode::Manual => a.rotation.clone(),
                RotationMode::Auto => plan.rotations.remove(&a.id).unwrap_or_default(),
            };
            (a.id, legs)
        })
        .collect()
}

/// Round trips per week scheduled per route and configuration: every
/// round trip flies segment 0 exactly once.
pub(crate) fn scheduled_round_trips(
    world: &World,
    data: &GameData,
    airline: AirlineId,
) -> BTreeMap<(RouteId, AircraftConfig), u16> {
    let mut weekly = BTreeMap::new();
    for (id, legs) in current_rotations(world, data, airline) {
        let config = world.aircraft[id.index()].config();
        for leg in legs.iter().filter(|l| l.segment == 0) {
            *weekly.entry((leg.route, config)).or_insert(0) += 1;
        }
    }
    weekly
}

pub(crate) fn route_class(route: &Route, data: &GameData) -> RouteClass {
    RouteClass::of(longest_market_km(data, &route.stops), &data.rules.service.route_class)
}

pub(crate) fn stop_codes(stops: &[AirportId], data: &GameData) -> Vec<String> {
    stops.iter().map(|&s| data.airport(s).iata_code.clone()).collect()
}

pub(crate) fn route_row(
    route: &Route,
    data: &GameData,
    scheduled: &BTreeMap<(RouteId, AircraftConfig), u16>,
    last: Option<&TurnReport>,
) -> RouteRow {
    let ramp_months = data.rules.demand.ramp_up.len() as u32;
    let assignments: Vec<AssignmentRow> = route
        .assignments
        .iter()
        .map(|a| AssignmentRow {
            config: config_view(a.config, data),
            weekly_round_trips: a.weekly_round_trips,
            scheduled_round_trips: scheduled.get(&(route.id, a.config)).copied().unwrap_or(0),
            seasonal: a.seasonal,
            fare_factor_bp: a.fare_factor_bp,
        })
        .collect();
    RouteRow {
        id: route.id,
        stops: route.stops.clone(),
        stop_codes: stop_codes(&route.stops, data),
        leg_km: route.leg_km.clone(),
        distance_km: route.flown_km(),
        weekly_round_trips: route.weekly_round_trips().min(u32::from(u16::MAX)) as u16,
        scheduled_round_trips: assignments.iter().map(|a| a.scheduled_round_trips).sum(),
        assignments,
        fare_levels_bp: route.fare_levels_bp,
        service_preset: route.service_preset,
        route_class: route_class(route, data),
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

/// A configuration of the airline's fleet, with whether and how much it can fly a route.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ConfigOption {
    /// The configuration.
    pub config: ConfigView,
    /// Aircraft of it that can fly this month.
    pub available: u32,
    /// Whether its range covers the route's longest leg.
    pub in_range: bool,
    /// Block time of every segment in round-trip order. Unit: minutes.
    pub block_minutes: Vec<u32>,
    /// Round trips one aircraft can fly per week, placed back to back
    /// within the curfew; the planner decides the real number.
    pub round_trips_per_aircraft_per_week: u32,
    /// About how many more round trips a week its automatic aircraft have
    /// time for on this route, on top of everything they already fly; 0 when
    /// they are fully used or it cannot fly the route. See
    /// [`crate::schedule::spare_round_trips`].
    pub spare_round_trips: u32,
}

/// Every configuration an airline has aircraft of this month, plus `keep`
/// (already assigned), sorted by configuration, with whether each can fly a
/// route over these stops and how much spare time its aircraft have for it.
fn config_options(
    world: &World,
    data: &GameData,
    airline: AirlineId,
    stops: &[AirportId],
    leg_km: &[u32],
    keep: &[AircraftConfig],
) -> Vec<ConfigOption> {
    let mut available: BTreeMap<AircraftConfig, u32> = keep.iter().map(|&c| (c, 0)).collect();
    for a in world.available_aircraft(airline) {
        *available.entry(a.config()).or_insert(0) += 1;
    }
    let longest = leg_km.iter().copied().max().unwrap_or(0);
    let ops = &data.rules.ops;
    let mut options: Vec<ConfigOption> = available
        .into_iter()
        .map(|(config, count)| {
            let t = data.aircraft_type(config.aircraft_type);
            let blocks = leg_round_trip_blocks(leg_km, t, data);
            ConfigOption {
                config: config_view(config, data),
                available: count,
                in_range: config_range_km(&config, data) >= longest,
                round_trips_per_aircraft_per_week: weekly_round_trip_capacity(&blocks, t.min_turnaround_minutes, ops),
                block_minutes: blocks,
                spare_round_trips: 0,
            }
        })
        .collect();
    let probes: Vec<(AircraftConfig, u32)> = options
        .iter()
        .map(|o| {
            let limit = if o.in_range {
                o.available * o.round_trips_per_aircraft_per_week
            } else {
                0
            };
            (o.config.config, limit)
        })
        .collect();
    let spare = spare_round_trips(world, data, airline, stops, leg_km, &probes);
    for (option, spare) in options.iter_mut().zip(spare) {
        option.spare_round_trips = spare;
    }
    options
}

/// One market a route serves, both directions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RouteMarket {
    /// Index of the first stop of the pair.
    pub from_stop: u8,
    /// Index of the second stop of the pair.
    pub to_stop: u8,
    /// IATA code of the first stop.
    pub from_code: String,
    /// IATA code of the second stop.
    pub to_code: String,
    /// Airport-to-airport distance. Unit: km.
    pub distance_km: u32,
    /// Suggested economy base fare. Unit: cents.
    pub suggested_fare_cents: i64,
    /// Economy base fare at the route's fare level. Unit: cents.
    pub base_fare_cents: i64,
    /// Economy fare bucket prices, cheapest first. Unit: cents.
    pub bucket_fares_cents: [i64; 4],
    /// First, business and premium economy fares. Unit: cents.
    pub premium_fares_cents: [i64; 3],
    /// Last month's passengers, both directions, if it flew.
    pub last_month_passengers: Option<u32>,
    /// Last month's demand, both directions, all carriers, if it flew.
    pub last_month_demand: Option<u32>,
    /// Airlines that flew passengers between the two cities last month
    /// (this one included), most passengers first.
    pub carriers: Vec<MarketCarrier>,
}

/// One airline's passengers in a city-pair market last month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct MarketCarrier {
    /// The airline.
    pub airline: AirlineId,
    /// Its name.
    pub name: String,
    /// Passengers flown in the market, both directions, on all its routes.
    pub passengers: u32,
    /// Those passengers as a share of the market's demand. Unit: basis points.
    pub share_bp: u32,
}

/// Airlines that flew passengers between two cities in a month, most first.
pub(crate) fn market_carriers(
    world: &World,
    report: &TurnReport,
    cities: (CityId, CityId),
    data: &GameData,
) -> Vec<MarketCarrier> {
    let ids = [data.market_id(cities.0, cities.1), data.market_id(cities.1, cities.0)];
    let mut by_airline: BTreeMap<AirlineId, u32> = BTreeMap::new();
    // Total demand per direction is the same on every route; count it once.
    let mut demand: BTreeMap<MarketId, u32> = BTreeMap::new();
    for route in &report.routes {
        for m in route.markets.iter().filter(|m| ids.contains(&Some(m.market))) {
            *by_airline.entry(route.airline).or_default() += m.boarded();
            demand.insert(m.market, m.market_demand);
        }
    }
    let total: u32 = demand.values().sum();
    let mut carriers: Vec<MarketCarrier> = by_airline
        .into_iter()
        .filter(|&(_, passengers)| passengers > 0)
        .map(|(airline, passengers)| MarketCarrier {
            airline,
            name: world.airline(airline).map_or_else(String::new, |a| a.name.clone()),
            passengers,
            share_bp: (u64::from(passengers) * 10000)
                .checked_div(u64::from(total))
                .unwrap_or(0) as u32,
        })
        .collect();
    carriers.sort_by(|a, b| b.passengers.cmp(&a.passengers).then(a.airline.cmp(&b.airline)));
    carriers
}

/// One segment of a route, with last month's seats and passengers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RouteSegment {
    /// Segment number in round-trip order.
    pub segment: u8,
    /// IATA code of the departure airport.
    pub from_code: String,
    /// IATA code of the arrival airport.
    pub to_code: String,
    /// Length. Unit: km.
    pub distance_km: u32,
    /// Seats flown last month per class (first, business, premium economy, economy).
    pub seats: [u32; 4],
    /// Passengers on board last month per class.
    pub boarded: [u32; 4],
}

/// Everything the route detail screen shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RouteDetail {
    /// The list row.
    pub row: RouteRow,
    /// Lowest allowed fare level. Unit: basis points.
    pub min_fare_level_bp: u16,
    /// Highest allowed fare level. Unit: basis points.
    pub max_fare_level_bp: u16,
    /// Whether any configuration flying the route has seats in each cabin
    /// class (first, business, premium economy, economy); a class without
    /// seats has no fare to set.
    pub classes_offered: [bool; 4],
    /// Markets served: every pair of stops that is a market, in stop order.
    pub markets: Vec<RouteMarket>,
    /// Segments in round-trip order.
    pub segments: Vec<RouteSegment>,
    /// Seats protected for the top buckets in manual discount mode. Unit: basis points.
    pub protection_bp: u16,
    /// How the route picks its discount seat share.
    pub discount_mode: DiscountMode,
    /// The route's demand factor in the coming month (season and economy
    /// over an average month).
    pub demand_factor: f64,
    /// Kind of month the demand factor makes the coming month.
    pub demand_season: DemandSeason,
    /// Discount seat share the route will sell in the coming month. Unit: basis points.
    pub discount_share_bp: u16,
    /// Tickets sold last month per cabin and bucket (all zero before the
    /// route has flown).
    pub ticket_sales: Vec<TicketSales>,
    /// Last month's results of each fare factor, when its configurations
    /// sell at different factors (empty otherwise).
    pub fare_groups: Vec<FareGroupReport>,
    /// Lowest and highest fare factor of a configuration. Unit: basis points.
    pub fare_factor_band_bp: [u16; 2],
    /// Overbooking rate. Unit: basis points.
    pub overbooking_bp: u16,
    /// Highest allowed overbooking rate. Unit: basis points.
    pub max_overbooking_bp: u16,
    /// Configurations that can fly the route (the assigned ones included).
    pub config_options: Vec<ConfigOption>,
    /// Results of every month the route flew, oldest first.
    pub history: Vec<RouteMonth>,
    /// Expected market demand over the coming months (season, growth and
    /// economy forecast).
    pub demand_outlook: Vec<DemandOutlookMonth>,
    /// Whether market carriers list other airlines: only with the market
    /// intelligence VP (`[vp] intel_role`), otherwise only this airline.
    pub has_intel: bool,
}

/// Fares of one market at per-class fare levels: economy base, economy
/// buckets and premium cabins.
pub(crate) fn market_fares(distance_km: u32, fare_levels_bp: &[u16; 4], data: &GameData) -> (i64, [i64; 4], [i64; 3]) {
    let base = market_base_fare_cents(distance_km, fare_levels_bp[CabinClass::Economy.index()], data);
    (
        base,
        data.rules.fares.ladder.map(|m| (base as f64 * m).round() as i64),
        premium_fares_cents(distance_km, fare_levels_bp, data),
    )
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
    let (min_bp, max_bp) = fare_level_band(data);
    let intel = crate::intel::has_intel(world, data, airline);
    let last = reports
        .last()
        .and_then(|rep| rep.routes.iter().find(|x| x.route == route));
    let mut markets = Vec::new();
    for i in 0..r.stops.len() {
        for j in i + 1..r.stops.len() {
            let (ci, cj) = (r.stop_cities[i], r.stop_cities[j]);
            if data.market_id(ci, cj).is_none() || data.market_id(cj, ci).is_none() {
                continue;
            }
            let distance_km =
                great_circle_km(data.airport(r.stops[i]).position, data.airport(r.stops[j]).position).round() as u32;
            let (base, buckets, premium) = market_fares(distance_km, &r.fare_levels_bp, data);
            let flown = last.map(|rep| {
                rep.markets
                    .iter()
                    .filter(|m| {
                        let pair = (usize::from(m.from_stop), usize::from(m.to_stop));
                        pair == (i, j) || pair == (j, i)
                    })
                    .fold((0, 0), |(p, d), m| (p + m.boarded(), d + m.market_demand))
            });
            markets.push(RouteMarket {
                from_stop: i as u8,
                to_stop: j as u8,
                from_code: data.airport(r.stops[i]).iata_code.clone(),
                to_code: data.airport(r.stops[j]).iata_code.clone(),
                distance_km,
                suggested_fare_cents: suggested_fare_cents(distance_km, data),
                base_fare_cents: base,
                bucket_fares_cents: buckets,
                premium_fares_cents: premium,
                last_month_passengers: flown.map(|f| f.0),
                last_month_demand: flown.map(|f| f.1),
                carriers: {
                    let mut carriers = reports
                        .last()
                        .map_or_else(Vec::new, |rep| market_carriers(world, rep, (ci, cj), data));
                    crate::intel::visible_carriers(&mut carriers, intel, airline);
                    carriers
                },
            });
        }
    }
    let segments = (0..r.segment_count())
        .map(|s| {
            let (from, to) = r.segment_airports(s);
            let flown = last.and_then(|rep| rep.segments.iter().find(|x| usize::from(x.segment) == s));
            RouteSegment {
                segment: s as u8,
                from_code: data.airport(from).iata_code.clone(),
                to_code: data.airport(to).iata_code.clone(),
                distance_km: r.segment_km(s),
                seats: flown.map_or([0; 4], |x| x.seats),
                boarded: flown.map_or([0; 4], |x| x.boarded),
            }
        })
        .collect();
    let assigned: Vec<AircraftConfig> = r.assignments.iter().map(|a| a.config).collect();
    let demand_factor = route_demand_factor(world, data, &r.stops);
    Some(RouteDetail {
        row: route_row(r, data, &scheduled, reports.last()),
        min_fare_level_bp: min_bp,
        max_fare_level_bp: max_bp,
        classes_offered: std::array::from_fn(|c| {
            r.assignments.iter().any(|a| config_view(a.config, data).seats[c] > 0)
        }),
        markets,
        segments,
        protection_bp: r.protection_bp,
        discount_mode: r.discount_mode,
        demand_factor,
        demand_season: DemandSeason::of(demand_factor, &data.rules.booking),
        discount_share_bp: (discount_share(r.discount_mode, r.protection_bp, demand_factor, &data.rules.booking)
            * 10000.0)
            .round() as u16,
        ticket_sales: ticket_sales(
            reports
                .last()
                .into_iter()
                .flat_map(|report| report.routes.iter().filter(|x| x.route == route))
                .flat_map(|x| x.markets.iter()),
        ),
        fare_groups: reports
            .last()
            .and_then(|report| report.routes.iter().find(|x| x.route == route))
            .map_or_else(Vec::new, |x| x.fare_groups.clone()),
        fare_factor_band_bp: {
            let (low, high) = aircraft_fare_factor_band(data);
            [low, high]
        },
        overbooking_bp: r.overbooking_bp,
        max_overbooking_bp: data.rules.booking.max_overbooking_bp,
        config_options: config_options(world, data, airline, &r.stops, &r.leg_km, &assigned),
        history: reports.iter().filter_map(|report| route_month(report, route)).collect(),
        demand_outlook: demand_outlook(world, data, &r.stops),
        has_intel: intel,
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
    /// Leased.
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
    /// Configuration: type, cabin layout and retrofits.
    pub config: ConfigView,
    /// Owned or leased.
    pub ownership: OwnershipView,
    /// First month the aircraft can fly; `None` once delivered.
    pub delivery: Option<GameDate>,
    /// First month it flies again after a refit or retrofit; `None` when not in the hangar.
    pub modification_until: Option<GameDate>,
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
    /// Whether it can be refitted or retrofitted now (delivered and not in the hangar).
    pub can_modify: bool,
    /// The check it is in the hangar for this month, if any (including one
    /// that starts this month).
    pub in_check: Option<CheckKind>,
    /// First month it flies again after that check.
    pub check_until: Option<GameDate>,
    /// The next check after any current one.
    pub next_check: CheckKind,
    /// First month of the next check.
    pub next_check_date: GameDate,
    /// Whether a check can be started this month (delivered, not in the hangar).
    pub can_start_check: bool,
    /// Month it was put into storage; `None` when not stored.
    pub stored_since: Option<GameDate>,
    /// First month it flies again once reactivation was ordered.
    pub reactivation_until: Option<GameDate>,
    /// One-off cost of storing it now, if it can be stored (active). Unit: cents.
    pub store_cost_cents: Option<i64>,
    /// One-off cost of reactivating it now, if it can be (stored, not
    /// already coming back). Unit: cents.
    pub reactivation_cost_cents: Option<i64>,
}

fn weekly_block(legs: &[RotationLeg], world: &World, data: &GameData, t: &AircraftType) -> u32 {
    legs.iter()
        .filter_map(|l| {
            let route = world.route(l.route)?;
            (usize::from(l.segment) < route.segment_count())
                .then(|| segment_block_minutes(route, usize::from(l.segment), t, data))
        })
        .sum()
}

/// Lists an airline's aircraft that have not left the fleet, in ID order.
///
/// # Arguments
/// * `world` - The preview world (queued commands applied).
pub fn fleet(world: &World, data: &GameData, airline: AirlineId) -> Vec<FleetRow> {
    let turn = world.date.turn_index();
    let rotations: BTreeMap<AircraftId, Vec<RotationLeg>> =
        current_rotations(world, data, airline).into_iter().collect();
    world
        .aircraft
        .iter()
        .filter(|a| a.airline == airline && a.status != AircraftStatus::Gone)
        .map(|a| {
            let t = data.aircraft_type(a.aircraft_type);
            let legs = rotations.get(&a.id).map_or(&[][..], Vec::as_slice);
            let (delivery, balance_due_cents) = match a.status {
                AircraftStatus::OnOrder {
                    delivery_turn,
                    balance_due_cents,
                } if delivery_turn > turn => (Some(GameDate::from_turn_index(delivery_turn)), balance_due_cents),
                _ => (None, 0),
            };
            let modification_until = match a.status {
                AircraftStatus::Modification { return_turn } if return_turn > turn => {
                    Some(GameDate::from_turn_index(return_turn))
                }
                _ => None,
            };
            let delivered = a.status == AircraftStatus::Active;
            let parked = matches!(a.status, AircraftStatus::Stored { return_turn: None, .. });
            let (stored_since, reactivation_until) = match a.status {
                AircraftStatus::Stored {
                    since_turn,
                    return_turn,
                } => (
                    Some(GameDate::from_turn_index(since_turn)),
                    return_turn.map(GameDate::from_turn_index),
                ),
                _ => (None, None),
            };
            let maintenance = &data.rules.maintenance;
            let (in_check, check_until) = match a.status {
                AircraftStatus::Maintenance { check, return_turn } if return_turn > turn => {
                    (Some(check), Some(GameDate::from_turn_index(return_turn)))
                }
                AircraftStatus::Active => match due_check(a, turn) {
                    Some(check) => (
                        Some(check),
                        Some(GameDate::from_turn_index(turn + check.downtime_turns(maintenance))),
                    ),
                    None => (None, None),
                },
                _ => (None, None),
            };
            // The check after any current one: starting a check restarts its intervals.
            let (next_check, next_check_turn) = match in_check {
                Some(check) if a.status == AircraftStatus::Active => {
                    let mut after = a.clone();
                    start_check(&mut after, check, turn, maintenance);
                    next_check(&after)
                }
                _ => next_check(a),
            };
            let (ownership, return_penalty_cents, sale_proceeds_cents) = match a.ownership {
                Ownership::Owned { book_value_cents } => (
                    OwnershipView::Owned { book_value_cents },
                    None,
                    (delivered || parked).then(|| sale_proceeds_cents(book_value_cents, data)),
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
                        (delivered || parked).then_some(penalty),
                        None,
                    )
                }
            };
            FleetRow {
                id: a.id,
                aircraft_type: a.aircraft_type,
                aircraft_type_code: t.type_code.clone(),
                config: config_view(a.config(), data),
                ownership,
                delivery,
                modification_until,
                balance_due_cents,
                age_months: a.age_months,
                rotation_mode: a.rotation_mode,
                weekly_legs: legs.len() as u32,
                weekly_block_minutes: weekly_block(legs, world, data, t),
                return_penalty_cents,
                sale_proceeds_cents,
                can_modify: delivered,
                in_check,
                check_until,
                next_check,
                next_check_date: GameDate::from_turn_index(next_check_turn),
                can_start_check: delivered && a.is_available_at(turn),
                stored_since,
                reactivation_until,
                store_cost_cents: delivered.then_some(data.rules.fleet.storage_entry_cents),
                reactivation_cost_cents: parked.then_some(data.rules.fleet.reactivation_cents),
            }
        })
        .collect()
}

/// The aircraft of one configuration in an airline's fleet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ConfigSummary {
    /// The configuration.
    pub config: ConfigView,
    /// Aircraft of it that can fly this month.
    pub available: u32,
    /// Aircraft of it still on order or in the hangar.
    pub coming: u32,
    /// Round trips per week assigned to it over all routes.
    pub assigned_round_trips: u32,
    /// Aircraft of it that [`crate::command::Command::ModifyConfiguration`] would change:
    /// delivered and not in the hangar.
    pub modifiable: u32,
    /// The lowest-ID modifiable aircraft, to price a change for one
    /// aircraft with [`cabin_preview`]; every one costs the same.
    pub sample_aircraft: Option<AircraftId>,
}

/// Lists the configurations of an airline's fleet, sorted by configuration.
///
/// One type with two cabin layouts or retrofit sets is two configurations,
/// each with its own aircraft.
pub fn fleet_configs(world: &World, data: &GameData, airline: AirlineId) -> Vec<ConfigSummary> {
    let turn = world.date.turn_index();
    let mut configs: BTreeMap<AircraftConfig, (u32, u32, u32)> = BTreeMap::new();
    let mut modifiable: BTreeMap<AircraftConfig, (u32, AircraftId)> = BTreeMap::new();
    for a in world
        .aircraft
        .iter()
        .filter(|a| a.airline == airline && a.status != AircraftStatus::Gone)
    {
        let entry = configs.entry(a.config()).or_default();
        if a.is_available_at(turn) {
            entry.0 += 1;
        } else {
            entry.1 += 1;
        }
        if a.status == AircraftStatus::Active {
            modifiable.entry(a.config()).or_insert((0, a.id)).0 += 1;
        }
    }
    for route in world.open_routes(airline) {
        for assignment in &route.assignments {
            configs.entry(assignment.config).or_default().2 += u32::from(assignment.weekly_round_trips);
        }
    }
    configs
        .into_iter()
        .map(|(config, (available, coming, assigned))| ConfigSummary {
            config: config_view(config, data),
            available,
            coming,
            assigned_round_trips: assigned,
            modifiable: modifiable.get(&config).map_or(0, |m| m.0),
            sample_aircraft: modifiable.get(&config).map(|m| m.1),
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
    /// Segment of the route, in round-trip order.
    pub segment: u8,
    /// Outbound or back.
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
    /// Its configuration.
    pub config: ConfigView,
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
    let aircraft = current_rotations(world, data, airline)
        .into_iter()
        .map(|(id, rotation)| {
            let a = &world.aircraft[id.index()];
            let t = data.aircraft_type(a.aircraft_type);
            let legs: Vec<TimelineLeg> = rotation
                .iter()
                .filter_map(|leg| {
                    let route = world.route(leg.route)?;
                    let segment = usize::from(leg.segment);
                    if segment >= route.segment_count() {
                        return None;
                    }
                    let (from, to, direction) = route.segment_stops(segment);
                    let block = segment_block_minutes(route, segment, t, data);
                    Some(TimelineLeg {
                        route: leg.route,
                        segment: leg.segment,
                        direction,
                        departure_minute: u32::from(leg.departure_minute),
                        arrival_minute: u32::from(leg.departure_minute) + block,
                        from_code: data.airport(route.stops[from]).iata_code.clone(),
                        to_code: data.airport(route.stops[to]).iata_code.clone(),
                    })
                })
                .collect();
            let weekly_block_minutes: u32 = legs.iter().map(|l| l.arrival_minute - l.departure_minute).sum();
            AircraftTimeline {
                aircraft: id,
                aircraft_type_code: t.type_code.clone(),
                config: config_view(a.config(), data),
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

/// One market between two stops of a planned route.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PlanMarket {
    /// Index of the first stop of the pair.
    pub from_stop: u8,
    /// Index of the second stop of the pair.
    pub to_stop: u8,
    /// IATA code of the first stop.
    pub from_code: String,
    /// IATA code of the second stop.
    pub to_code: String,
    /// Airport-to-airport distance. Unit: km.
    pub distance_km: u32,
    /// Expected demand this month from the first city to the second, all
    /// carriers, at the suggested fare. Unit: passengers per month.
    pub demand_out: u32,
    /// The same in the other direction.
    pub demand_back: u32,
    /// Share of `demand_out + demand_back` that is business travel. Unit: basis points.
    pub business_share_bp: u32,
    /// Suggested economy base fare. Unit: cents.
    pub suggested_fare_cents: i64,
}

/// What the route planner shows for a list of stops picked on the map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct MarketInfo {
    /// Airports in outbound order.
    pub stops: Vec<AirportId>,
    /// Their IATA codes.
    pub stop_codes: Vec<String>,
    /// The city each stop serves, if any.
    pub city_names: Vec<Option<String>>,
    /// Great-circle distance of each outbound leg. Unit: km.
    pub leg_km: Vec<u32>,
    /// Length flown one way over every leg. Unit: km.
    pub distance_km: u32,
    /// Why no route can be opened through the stops, if one cannot.
    pub problem: Option<CommandError>,
    /// Every pair of stops that is a market, in stop order.
    pub markets: Vec<PlanMarket>,
    /// Lowest allowed fare level. Unit: basis points.
    pub min_fare_level_bp: u16,
    /// Highest allowed fare level. Unit: basis points.
    pub max_fare_level_bp: u16,
    /// Most airports a route may have.
    pub max_stops: u32,
    /// The airline's open route through the same stops, if it already flies it.
    pub existing_route: Option<RouteId>,
    /// Class of the route by its longest market.
    pub route_class: RouteClass,
    /// The airline's default service preset for that class.
    pub default_service_preset: ServicePresetId,
    /// Configurations the airline can fly the route with now: aircraft
    /// available this month and range for every leg. Others are left out.
    pub configs: Vec<ConfigOption>,
    /// Expected demand of all markets over the coming months (season,
    /// growth and economy forecast).
    pub demand_outlook: Vec<DemandOutlookMonth>,
}

/// Describes a route through `stops` for the route planner.
///
/// # Arguments
/// * `world` - The preview world (queued commands applied).
/// * `stops` - Airports in outbound order.
///
/// Returns `None` if a stop does not exist or fewer than two are given.
pub fn market_info(world: &World, data: &GameData, airline: AirlineId, stops: &[AirportId]) -> Option<MarketInfo> {
    if stops.len() < 2 || stops.iter().any(|s| s.index() >= data.airports.len()) {
        return None;
    }
    let geometry = route_geometry(data, stops);
    let leg_km: Vec<u32> = stops
        .windows(2)
        .map(|w| great_circle_km(data.airport(w[0]).position, data.airport(w[1]).position).round() as u32)
        .collect();
    let cities: Vec<Option<CityId>> = stops.iter().map(|s| data.airport_city[s.index()]).collect();
    let conditions = current_conditions(world, data);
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
    let mut markets = Vec::new();
    for i in 0..stops.len() {
        for j in i + 1..stops.len() {
            let (Some(ci), Some(cj)) = (cities[i], cities[j]) else {
                continue;
            };
            if ci == cj {
                continue;
            }
            let (Some(out), Some(back)) = (data.market_id(ci, cj), data.market_id(cj, ci)) else {
                continue;
            };
            let (out, back) = (demand(out), demand(back));
            let total = out.total() + back.total();
            let distance_km =
                great_circle_km(data.airport(stops[i]).position, data.airport(stops[j]).position).round() as u32;
            markets.push(PlanMarket {
                from_stop: i as u8,
                to_stop: j as u8,
                from_code: data.airport(stops[i]).iata_code.clone(),
                to_code: data.airport(stops[j]).iata_code.clone(),
                distance_km,
                demand_out: out.total().round() as u32,
                demand_back: back.total().round() as u32,
                business_share_bp: if total > 0.0 {
                    ((out.business + back.business) / total * 10000.0).round() as u32
                } else {
                    0
                },
                suggested_fare_cents: suggested_fare_cents(distance_km, data),
            });
        }
    }
    let existing_route = world.open_routes(airline).find(|r| r.has_stops(stops)).map(|r| r.id);
    let route_class = RouteClass::of(longest_market_km(data, stops), &data.rules.service.route_class);
    let default_service_preset = world
        .airline(airline)
        .map_or_else(ServicePresetId::default, |a| a.service_defaults.preset(route_class));
    let problem = match (geometry, existing_route) {
        (Err(e), _) => Some(e),
        (Ok(_), Some(id)) => Some(CommandError::DuplicateRoute(id)),
        (Ok(_), None) => None,
    };
    let (min_bp, max_bp) = fare_level_band(data);
    Some(MarketInfo {
        stops: stops.to_vec(),
        stop_codes: stop_codes(stops, data),
        city_names: cities.iter().map(|c| c.map(|c| data.city(c).name.clone())).collect(),
        distance_km: leg_km.iter().sum(),
        configs: config_options(world, data, airline, stops, &leg_km, &[]),
        leg_km,
        problem,
        markets,
        min_fare_level_bp: min_bp,
        max_fare_level_bp: max_bp,
        max_stops: data.rules.network.max_route_airports as u32,
        existing_route,
        route_class,
        default_service_preset,
        demand_outlook: demand_outlook(world, data, stops),
    })
}

/// One route's line in the monthly report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ReportRoute {
    /// The route.
    pub route: RouteId,
    /// IATA codes of its airports in outbound order.
    pub stop_codes: Vec<String>,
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
    /// Tickets sold per cabin and bucket over all the airline's routes
    /// (direct passengers).
    pub ticket_sales: Vec<TicketSales>,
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
    /// Flights scheduled (flown or cancelled).
    pub flights_scheduled: u32,
    /// Share of scheduled flights that departed on time. Unit: basis points.
    pub on_time_bp: u32,
    /// Flights cancelled.
    pub flights_cancelled: u32,
    /// Legs random events cancelled (part of `flights_cancelled`).
    pub flights_cancelled_by_events: u32,
    /// Technical failures.
    pub technical_failures: u32,
    /// Technical failures a spare aircraft covered.
    pub spare_swaps: u32,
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
                stop_codes: stop_codes(&r.stops, data),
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
            | TurnEvent::ModificationDone { aircraft }
            | TurnEvent::AircraftReactivated { aircraft }
            | TurnEvent::LeaseExtended { aircraft, .. }
            | TurnEvent::CheckAnnounced { aircraft, .. }
            | TurnEvent::CheckStarted { aircraft, .. }
            | TurnEvent::CheckDone { aircraft, .. }
            | TurnEvent::RotationReset { aircraft } => owns_aircraft(*aircraft),
            TurnEvent::TripsNotScheduled { route, .. } => owns_route(*route),
            TurnEvent::EventStarted { event } => crate::events::concerns(event, world, data, airline),
            TurnEvent::NegativeCash { airline: x, .. }
            | TurnEvent::SlotsLost { airline: x, .. }
            | TurnEvent::SlotsAllocated { airline: x, .. }
            | TurnEvent::SeasonalSchedulesApplied { airline: x, .. }
            | TurnEvent::PropertyOpened { airline: x, .. }
            | TurnEvent::NamingRightsEnded { airline: x, .. } => *x == airline,
            // News about other airlines failing and being sold is public.
            TurnEvent::Bankrupt { .. }
            | TurnEvent::AirlineListed { .. }
            | TurnEvent::AirlineSold { .. }
            | TurnEvent::AirlineDissolved { .. } => true,
        })
        .cloned()
        .collect();
    Some(MonthlyReport {
        date: report.date,
        ticket_sales: ticket_sales(
            report
                .routes
                .iter()
                .filter(|r| r.airline == airline)
                .flat_map(|r| r.markets.iter()),
        ),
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
        flights_scheduled: a.flights_scheduled,
        on_time_bp: on_time_bp(a.flights_on_time, a.flights_scheduled),
        flights_cancelled: a.flights_cancelled,
        flights_cancelled_by_events: a.flights_cancelled_by_events,
        technical_failures: a.technical_failures,
        spare_swaps: a.spare_swaps,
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

/// Where an airline on the competitor list stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompetitorStatus {
    /// Operating.
    Flying,
    /// Bankrupt and listed for sale.
    ForSale {
        /// Asking price. Unit: cents.
        price_cents: i64,
        /// Debt and overdraft the buyer assumes. Unit: cents.
        assumed_debt_cents: i64,
        /// Last month it can be bought.
        until: GameDate,
        /// Routes the buyer would reopen.
        routes: u32,
        /// Whether the viewing airline has the cash to buy it now.
        can_buy: bool,
    },
    /// Bankrupt, not for sale (the player's own airline).
    Bankrupt,
    /// Sold or dissolved: no longer in the game. Listed so old reports can
    /// still name it.
    Gone,
}

/// One airline on the competitor list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CompetitorRow {
    /// The airline.
    pub airline: AirlineId,
    /// Its name.
    pub name: String,
    /// Whether it is the viewing airline.
    pub is_self: bool,
    /// Key of its AI profile (`low_cost`, `full_service`, `regional`);
    /// `None` for the player.
    pub profile: Option<String>,
    /// IATA code of the home base.
    pub hub_code: String,
    /// City of the home base.
    pub hub_city: String,
    /// Open routes.
    pub routes: u32,
    /// Aircraft in the fleet.
    pub aircraft: u32,
    /// Last month's passengers.
    pub passengers: u32,
    /// Last month's revenue. Unit: cents.
    pub revenue_cents: i64,
    /// Last month's profit. Unit: cents.
    pub profit_cents: i64,
    /// Last month's load factor. Unit: basis points.
    pub load_factor_bp: u32,
    /// Brand score, 0..=1000.
    pub brand_score: u16,
    /// Flying, for sale or bankrupt.
    pub status: CompetitorStatus,
}

/// Lists every airline, the viewing airline first, then by last month's
/// revenue. Airlines that were sold or dissolved come last, marked
/// [`CompetitorStatus::Gone`].
///
/// # Arguments
/// * `viewer` - The player's airline: marked as self, and the one whose cash
///   decides whether a listed airline can be bought.
/// * `last` - Last month's report, if a month was played.
pub fn competitors(world: &World, data: &GameData, viewer: AirlineId, last: Option<&TurnReport>) -> Vec<CompetitorRow> {
    let cash = world.airline(viewer).map_or(0, |a| a.cash_cents);
    let mut rows: Vec<CompetitorRow> = world
        .airlines
        .iter()
        .map(|a| {
            let month = last.and_then(|r| r.airlines.get(a.id.index()));
            let hub = data.airport(a.home_base);
            let status = match (&a.sale, a.bankrupt) {
                _ if a.dissolved => CompetitorStatus::Gone,
                (Some(sale), _) => CompetitorStatus::ForSale {
                    price_cents: sale.price_cents,
                    assumed_debt_cents: a.debt_cents + (-a.cash_cents).max(0),
                    until: GameDate::from_turn_index(sale.until_turn),
                    routes: sale.routes.len() as u32,
                    can_buy: a.id != viewer && cash >= sale.price_cents,
                },
                (None, true) => CompetitorStatus::Bankrupt,
                (None, false) => CompetitorStatus::Flying,
            };
            CompetitorRow {
                airline: a.id,
                name: a.name.clone(),
                is_self: a.id == viewer,
                profile: a.ai_profile.clone(),
                hub_code: hub.iata_code.clone(),
                hub_city: data.airport_city[hub.id.index()]
                    .map_or_else(|| hub.municipality.clone(), |c| data.city(c).name.clone()),
                routes: world.open_routes(a.id).count() as u32,
                aircraft: world
                    .aircraft
                    .iter()
                    .filter(|x| x.airline == a.id && x.is_in_fleet())
                    .count() as u32,
                passengers: month.map_or(0, |m| m.passengers),
                revenue_cents: month.map_or(0, |m| m.ledger.revenue()),
                profit_cents: month.map_or(0, |m| m.ledger.profit()),
                load_factor_bp: month.map_or(0, |m| m.load_factor_bp),
                brand_score: a.brand_score,
                status,
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        let gone = |r: &CompetitorRow| r.status == CompetitorStatus::Gone;
        b.is_self
            .cmp(&a.is_self)
            .then(gone(a).cmp(&gone(b)))
            .then(b.revenue_cents.cmp(&a.revenue_cents))
            .then(a.airline.cmp(&b.airline))
    });
    rows
}
