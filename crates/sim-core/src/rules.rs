//! Gameplay rules loaded from `rules.toml`.
//!
//! Every tunable number of the simulation lives here; the code reads these
//! values and never embeds its own. Each field's unit and valid range are
//! documented next to the key in `data/rules.toml`, which is the source of
//! truth for those comments.

use serde::Deserialize;

use crate::cabin::{CabinClass, Legroom};
use crate::error::DataError;
use crate::world::RouteClass;

const FILE: &str = "rules.toml";

/// All gameplay rules.
#[allow(missing_docs)] // Fields mirror `rules.toml`, where each key is documented.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub demand: DemandRules,
    pub share: ShareRules,
    pub outside_option: OutsideOptionRules,
    pub fares: FareRules,
    pub booking: BookingRules,
    pub ops: OpsRules,
    pub operations: OperationsRules,
    pub maintenance: MaintenanceRules,
    pub costs: CostRules,
    pub service: crate::service::ServiceRules,
    pub service_score: ServiceScoreRules,
    pub fleet: FleetRules,
    pub used_market: UsedMarketRules,
    pub network: NetworkRules,
    pub cabin: CabinRules,
    pub retrofit: RetrofitRuleSet,
    pub finance: FinanceRules,
    pub slots: SlotRules,
    pub hubs: HubRules,
    pub vp: crate::vp::VpRules,
    pub economy: EconomyRules,
    pub events: EventRules,
    pub property: PropertyRules,
    pub map: MapRules,
}

/// Gravity-model demand rules (`[demand]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DemandRules {
    pub population_exponent: f64,
    pub income_exponent: f64,
    pub distance_exponent: f64,
    pub min_distance_km: f64,
    pub max_distance_km: f64,
    pub min_population_product: f64,
    pub short_haul_km: f64,
    pub short_haul_elasticity_factor: f64,
    pub min_monthly_passengers: f64,
    pub growth_per_year: f64,
    pub noise_sigma: f64,
    pub ramp_up: Vec<f64>,
    pub business: BusinessDemandRules,
    pub leisure: LeisureDemandRules,
}

/// Business segment demand rules (`[demand.business]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BusinessDemandRules {
    pub scale: f64,
    pub elasticity: f64,
    pub season_curve: String,
    pub economy_sensitivity: f64,
    pub air_share_midpoint_km: f64,
    pub air_share_width_km: f64,
}

/// Leisure segment demand rules (`[demand.leisure]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeisureDemandRules {
    pub scale: f64,
    pub elasticity: f64,
    pub economy_sensitivity: f64,
    pub air_share_midpoint_km: f64,
    pub air_share_width_km: f64,
}

/// Routes with stops (`[network]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkRules {
    pub max_route_airports: usize,
}

/// Cabin classes, pitches and the class split of demand (`[cabin]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CabinRules {
    pub first_pitch_in: u32,
    pub business_pitch_narrow_in: u32,
    pub business_pitch_wide_in: u32,
    pub premium_economy_pitch_narrow_in: u32,
    pub premium_economy_pitch_wide_in: u32,
    pub economy_pitch_in: [u32; 3],
    pub economy_legroom_quality: [f64; 3],
    pub spill_down_share: f64,
    pub fare_multiplier_regional: [f64; 3],
    pub fare_multiplier_continental: [f64; 3],
    pub fare_multiplier_long_haul: [f64; 3],
    pub premium_fare_elasticity: f64,
    pub business_demand_regional: [f64; 3],
    pub business_demand_continental: [f64; 3],
    pub business_demand_long_haul: [f64; 3],
    pub leisure_demand_regional: [f64; 3],
    pub leisure_demand_continental: [f64; 3],
    pub leisure_demand_long_haul: [f64; 3],
    pub service_cost_multiplier: [f64; 4],
    pub crew_seat_weight: [f64; 4],
    pub ancillary_multiplier: [f64; 4],
    pub refit_cents_per_seat: i64,
    pub presets: CabinPresetRules,
}

impl CabinRules {
    /// Fare multiples of first, business and premium economy for a market of this class.
    pub fn fare_multipliers(&self, class: RouteClass) -> [f64; 3] {
        match class {
            RouteClass::Regional => self.fare_multiplier_regional,
            RouteClass::Continental => self.fare_multiplier_continental,
            RouteClass::LongHaul => self.fare_multiplier_long_haul,
        }
    }

    /// Shares of business and leisure passengers wanting first, business and
    /// premium economy in a market of this class.
    pub fn premium_demand(&self, class: RouteClass) -> ([f64; 3], [f64; 3]) {
        match class {
            RouteClass::Regional => (self.business_demand_regional, self.leisure_demand_regional),
            RouteClass::Continental => (self.business_demand_continental, self.leisure_demand_continental),
            RouteClass::LongHaul => (self.business_demand_long_haul, self.leisure_demand_long_haul),
        }
    }

    /// Economy pitch for a legroom option. Unit: inches.
    pub fn economy_pitch(&self, legroom: Legroom) -> u32 {
        self.economy_pitch_in[legroom.index()]
    }
}

/// The six cabin layout presets (`[cabin.presets.*]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CabinPresetRules {
    pub business_regional: CabinPresetRule,
    pub business_continental: CabinPresetRule,
    pub business_long_haul: CabinPresetRule,
    pub leisure_regional: CabinPresetRule,
    pub leisure_continental: CabinPresetRule,
    pub leisure_long_haul: CabinPresetRule,
}

/// One cabin layout preset: seating-length shares of first, business and
/// premium economy by body, and the economy legroom.
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CabinPresetRule {
    pub narrow: [f64; 3],
    pub wide: [f64; 3],
    pub legroom: Legroom,
}

/// Retrofit rules (`[retrofit]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetrofitRuleSet {
    pub downtime_turns: u32,
    pub efficient_engines: RetrofitRule,
    pub long_range_tank: RetrofitRule,
    pub wifi: RetrofitRule,
}

/// Price and effect of one retrofit.
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetrofitRule {
    pub price_share: f64,
    pub price_cents: i64,
    pub monthly_cents: i64,
    pub fuel_burn_factor: f64,
    pub range_factor: f64,
    pub quality_bonus: f64,
}

/// Market-share logit rules (`[share]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShareRules {
    pub frequency_exponent: f64,
    pub business: SegmentShareRules,
    pub leisure: SegmentShareRules,
}

/// Logit coefficients of one passenger segment.
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SegmentShareRules {
    pub quality: f64,
    pub price: f64,
    pub time_per_hour: f64,
    pub perceived_bucket: usize,
    pub awareness: f64,
    pub lounge: f64,
}

/// The outside option of the share model (`[outside_option]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutsideOptionRules {
    pub coverage: f64,
    pub seats_per_departure: f64,
    pub min_weekly_frequency: f64,
    pub quality: f64,
    pub business_fare_ratio: f64,
    pub leisure_fare_ratio: f64,
    pub time_factor: f64,
    pub cruise_kmh: f64,
}

/// Reference fares and the fare ladder (`[fares]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FareRules {
    pub reference_base_cents: i64,
    pub reference_cents_per_km: f64,
    pub taper_from_km: f64,
    pub tapered_cents_per_km: f64,
    pub max_adjustment: f64,
    pub ladder: [f64; 4],
    pub aircraft_fare_factor_range: [f64; 2],
}

/// Booking simulation rules (`[booking]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookingRules {
    pub leisure_period_weights: [f64; 4],
    pub business_period_weights: [f64; 4],
    pub open_until_period: [usize; 4],
    pub leisure_min_bucket: usize,
    pub business_min_bucket: usize,
    pub leisure_max_bucket: usize,
    pub leisure_upsell_rate: f64,
    pub saver_max_share: f64,
    pub no_show_rate: [f64; 4],
    pub refundable: [bool; 4],
    pub default_protection_bp: u16,
    pub default_overbooking_bp: u16,
    pub max_overbooking_bp: u16,
    pub denied_boarding_compensation_cents: i64,
    pub premium_ladder: [f64; 2],
    pub auto_discount_base: f64,
    pub auto_discount_sensitivity: f64,
    pub auto_discount_range: [f64; 2],
    pub low_season_below: f64,
    pub peak_season_above: f64,
}

/// Operations and scheduling rules (`[ops]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpsRules {
    pub taxi_minutes: u32,
    pub airport_open_minute: u32,
    pub airport_close_minute: u32,
    pub departure_slot_minutes: u16,
    pub departures_per_slot: [u8; 3],
}

/// Delays, technical failures and cancellations (`[operations]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationsRules {
    pub primary_delay_probability: f64,
    pub primary_delay_median_minutes: f64,
    pub primary_delay_sigma: f64,
    pub congestion_multiplier: [f64; 3],
    pub technical_failure_probability: f64,
    pub technical_failure_per_year: f64,
    pub technical_failure_delay_minutes: u32,
    pub spare_swap_delay_minutes: u32,
    pub spare_swaps_per_month: u32,
    pub on_time_minutes: u32,
    pub en_route_recovery_minutes: u32,
    pub cancel_after_minutes: u32,
    pub delay_cents_per_seat_minute: i64,
    pub cancellation_cents_per_passenger: i64,
    pub max_turnaround_buffer_minutes: u16,
}

/// Heavy maintenance checks (`[maintenance]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaintenanceRules {
    pub c_check_interval_turns: u32,
    pub c_check_downtime_turns: u32,
    pub c_check_cost_share: f64,
    pub d_check_interval_turns: u32,
    pub d_check_downtime_turns: u32,
    pub d_check_cost_share: f64,
    pub warning_turns: u32,
}

/// Unit costs (`[costs]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CostRules {
    pub fuel_cents_per_kg: i64,
    pub fuel_load_share: f64,
    pub landing_cents_per_tonne: i64,
    pub passenger_fee_cents: i64,
    pub navigation_cents_per_100km: i64,
    pub handling_cents_per_seat: i64,
    pub handling_cents_per_passenger: i64,
    pub cockpit_cents_per_block_hour: i64,
    pub cabin_cents_per_block_hour_per_seat: i64,
    pub distribution_share: f64,
    pub overhead_cents_per_month: i64,
    pub overhead_cents_per_aircraft: i64,
    pub overhead_cents_per_family: i64,
    pub route_launch_cents: i64,
}

/// Distance limits of the route classes (`[service.route_class]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteClassRules {
    pub regional_max_km: u32,
    pub continental_max_km: u32,
}

/// Service and brand score rules (`[service_score]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceScoreRules {
    pub denied_boarding_penalty_per_percent: u16,
    pub age_penalty_from_years: u32,
    pub age_penalty_per_year: u16,
    pub on_time_target_percent: f64,
    pub late_penalty_per_percent: u16,
    pub cancellation_penalty_per_percent: u16,
    pub brand_window_months: usize,
}

/// Fleet rules (`[fleet]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleetRules {
    pub new_delivery_turns: u32,
    pub dry_lease_min_term_turns: u32,
    pub early_return_penalty_share: f64,
    pub depreciation_years: u32,
    pub residual_share: f64,
    pub purchase_deposit_share: f64,
    pub resale_discount: f64,
    pub used_max_age_years: u32,
    pub used_rent_decline_per_year: f64,
    pub used_rent_floor_share: f64,
    pub used_delivery_turns: u32,
    pub used_lease_delivery_turns: u32,
    pub storage_monthly_cents: i64,
    pub storage_entry_cents: i64,
    pub reactivation_cents: i64,
    pub reactivation_turns: u32,
}

/// Used aircraft on offer (`[used_market]`); see [`crate::used_market`].
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsedMarketRules {
    pub listings_per_age_year: u32,
    pub listing_turns: u32,
    pub price_spread: f64,
    pub check_value_share: f64,
    pub price_step_cents: i64,
    pub rent_step_cents: i64,
}

/// Finance rules (`[finance]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinanceRules {
    pub debt_interest_per_year: f64,
    pub base_credit_cents: i64,
    pub loan_to_value: f64,
    pub bankruptcy_after_negative_turns: u8,
    pub sale_listing_turns: u32,
    pub sale_price_share_of_owned_book: f64,
    pub sale_min_price_cents: i64,
}

/// Airport slot rules (`[slots]`); see [`crate::slots`].
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlotRules {
    pub coordinated_max_rank: u32,
    pub capacity_weekly_movements: u32,
    pub start_headroom: f64,
    pub season_start_months: [u8; 2],
    pub use_threshold: f64,
    pub new_entrant_max_movements: u32,
    pub new_entrant_pool_share: f64,
}

/// Hub and connection rules (`[hubs]`); see [`crate::connections`].
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HubRules {
    pub min_connection_minutes: u16,
    pub max_connection_minutes: u16,
    pub max_circuity: f64,
    pub max_extra_hubs: u8,
    pub monthly_cost_cents: i64,
    pub leisure_min_tourism_ratio: f64,
    pub leisure_max_business_index: f64,
    pub long_haul: LongHaulHours,
    pub schedules: HubTimetables,
}

/// When long-haul flights leave a hub (`[hubs.long_haul]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LongHaulHours {
    pub westbound_min_zone_minutes: u16,
    pub westbound_windows: Vec<[u16; 2]>,
    pub overnight_windows: Vec<[u16; 2]>,
}

/// Departure windows of each hub schedule (`[hubs.schedules]`); see
/// [`HubSchedule`](crate::hub_schedule::HubSchedule).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HubTimetables {
    pub business: Vec<DepartureWindow>,
    pub connecting: Vec<DepartureWindow>,
    pub gateway: Vec<DepartureWindow>,
}

/// One departure window of regional and continental flights.
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepartureWindow {
    pub start_minute: u16,
    pub end_minute: u16,
    pub business: u8,
    pub leisure: u8,
}

/// Whether `[start, end]` windows follow each other without overlap and end within the day.
fn are_in_order(mut windows: impl Iterator<Item = [u16; 2]>) -> bool {
    let mut free_from = 0;
    windows.all(|[start, end]| {
        let fits = free_from <= start && start <= end && end < 1440;
        free_from = end + 1;
        fits
    })
}

impl HubTimetables {
    /// Whether every schedule has windows in order that do not overlap, end
    /// within the day and give each kind of flight somewhere to go.
    fn is_valid(&self) -> bool {
        [&self.business, &self.connecting, &self.gateway].iter().all(|windows| {
            are_in_order(windows.iter().map(|w| [w.start_minute, w.end_minute]))
                && windows.iter().any(|w| w.business > 0)
                && windows.iter().any(|w| w.leisure > 0)
        })
    }
}

/// Internal economy model (`[economy]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EconomyRules {
    pub business_reversion: f64,
    pub business_sigma: f64,
    pub cycle_amplitude: f64,
    pub cycle_period_months: u32,
    pub fuel_reversion: f64,
    pub fuel_sigma: f64,
    pub fuel_business_correlation: f64,
    pub index_floor: f64,
    pub index_ceiling: f64,
    pub volatility_none: f64,
    pub volatility_mild: f64,
    pub volatility_severe: f64,
    pub recession_chance: f64,
    pub recession_depth: f64,
    pub boom_chance: f64,
    pub boom_depth: f64,
    pub shock_build_months: u32,
    pub shock_recovery: f64,
    pub region_reversion: f64,
    pub region_sigma: f64,
    pub forecast_months: u32,
    pub forecast_band_z: f64,
    pub phase_neutral_band: f64,
    pub regions: Vec<RegionRules>,
}

/// One economic region (`[[economy.regions]]`); cities name it in `cities.csv`.
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionRules {
    pub key: String,
    pub world_beta: f64,
    pub growth_offset_per_year: f64,
}

/// Random events (`[events]`); see [`crate::events`].
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventRules {
    pub frequency_scale: [f64; 3],
    pub cancellation_cents_per_passenger: i64,
    pub weather: DisruptionRules,
    pub weather_season_multiplier: f64,
    pub weather_winter_min_lat_deg: f64,
    pub weather_tropics_max_lat_deg: f64,
    pub strike: DisruptionRules,
    pub ash: DisruptionRules,
    pub ash_radius_km: [u32; 2],
    pub volcanoes: Vec<VolcanoRules>,
    pub epidemic: EpidemicRules,
    pub pandemic: EpidemicRules,
    pub epidemic_end_below_bp: u16,
    pub fuel_shock_chance: f64,
    pub fuel_shock_rise: [f64; 2],
}

/// Airport property, stadium naming rights and brand awareness
/// (`[property]`); see [`crate::property`].
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PropertyRules {
    pub resale_share: f64,
    pub lounge: LoungeRules,
    pub hotel: HotelRules,
    pub retail: RetailRules,
    pub naming: NamingRules,
    pub awareness: AwarenessRules,
}

/// Lounges (`[property.lounge]`). Arrays are by airport size: large, medium.
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoungeRules {
    pub build_cents: [i64; 2],
    pub build_turns: u32,
    pub life_years: u32,
    pub upkeep_cents_per_month: [i64; 2],
    pub cents_per_visit: i64,
}

/// Hotels (`[property.hotel]`). Arrays are by airport size: large, medium.
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HotelRules {
    pub build_cents: [i64; 2],
    pub build_turns: u32,
    pub life_years: u32,
    pub rooms: [u32; 2],
    pub room_rate_cents: i64,
    pub occupancy: f64,
    pub max_occupancy: f64,
    pub operating_share: f64,
}

/// Parking and retail concessions (`[property.retail]`). Arrays are by
/// airport size: large, medium.
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetailRules {
    pub build_cents: [i64; 2],
    pub build_turns: u32,
    pub life_years: u32,
    pub upkeep_cents_per_month: [i64; 2],
    pub cents_per_passenger: i64,
}

/// Stadium naming rights (`[property.naming]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamingRules {
    pub min_population_thousands: u32,
    pub fee_cents_per_month: i64,
    pub population_exponent: f64,
    pub term_turns: u32,
    pub cancel_share: f64,
}

/// Brand awareness per city (`[property.awareness]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AwarenessRules {
    pub naming_target: f64,
    pub hotel_target: f64,
    pub grow: f64,
    pub fade: f64,
}

/// Chance and size of one kind of airport closure.
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisruptionRules {
    pub chance: f64,
    pub days: [u8; 2],
    pub cancel_share: [f64; 2],
}

/// A volcano that can erupt.
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VolcanoRules {
    pub name: String,
    pub lat_deg: f64,
    pub lon_deg: f64,
}

/// Chance, depth and recovery of an epidemic or a pandemic.
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EpidemicRules {
    pub chance: f64,
    pub depth: [f64; 2],
    pub recovery: f64,
}

/// Map display settings (`[map]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapRules {
    pub arc_step_km: f64,
    pub importance: ImportanceRules,
    pub traffic: TrafficRules,
}

/// How the map colours traffic, demand and supply (`[map.traffic]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrafficRules {
    pub busy_weekly_movements: Vec<u32>,
    pub airport_monthly_demand: Vec<u32>,
    pub link_monthly_demand: Vec<u32>,
    pub max_links: usize,
    pub short_supply_below_bp: u32,
    pub ample_supply_above_bp: u32,
}

/// How airports are ranked for the map (`[map.importance]`).
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportanceRules {
    pub runway_length_exponent: f64,
    pub extra_long_runway_weight: f64,
    pub medium_airport_weight: f64,
    pub world_top_rank: u32,
    pub world_major_rank: u32,
    pub city_population_exponent: f64,
    pub city_income_exponent: f64,
    pub hub_exponent: f64,
}

impl Rules {
    /// Parses and validates the contents of `rules.toml`.
    ///
    /// # Errors
    /// [`DataError::Toml`] for syntax errors, unknown or missing keys, and
    /// [`DataError::OutOfRange`] for values that break the documented ranges
    /// in ways the simulation cannot handle.
    pub fn from_toml(text: &str) -> Result<Self, DataError> {
        let rules: Rules = toml::from_str(text).map_err(|source| DataError::Toml { file: FILE, source })?;
        rules.validate()?;
        Ok(rules)
    }

    fn validate(&self) -> Result<(), DataError> {
        let check = |ok: bool, field: &str, reason: &str| {
            if ok {
                Ok(())
            } else {
                Err(DataError::OutOfRange {
                    file: FILE,
                    field: field.into(),
                    reason: reason.into(),
                })
            }
        };
        check(
            self.ops.airport_open_minute < self.ops.airport_close_minute && self.ops.airport_close_minute <= 1440,
            "ops.airport_open_minute",
            "must satisfy open < close <= 1440",
        )?;
        check(
            (1..=60).contains(&self.ops.departure_slot_minutes)
                && 60 % self.ops.departure_slot_minutes == 0
                && self.ops.departures_per_slot.iter().all(|&n| n >= 1),
            "ops.departure_slot_minutes",
            "must divide 60, with departures_per_slot >= 1",
        )?;
        check(
            (10.0..=1000.0).contains(&self.map.arc_step_km),
            "map.arc_step_km",
            "must be within 10..=1000",
        )?;
        check(
            (0.0..=1.0).contains(&self.costs.fuel_load_share) && (0.0..=0.3).contains(&self.costs.distribution_share),
            "costs.fuel_load_share",
            "fuel_load_share must be within 0..=1 and distribution_share within 0..=0.3",
        )?;
        let imp = &self.map.importance;
        check(
            (0.0..=5.0).contains(&imp.runway_length_exponent)
                && (0.0..=2.0).contains(&imp.extra_long_runway_weight)
                && (0.0..=1.0).contains(&imp.medium_airport_weight)
                && (0.0..=2.0).contains(&imp.city_population_exponent)
                && (0.0..=3.0).contains(&imp.city_income_exponent)
                && (0.0..=3.0).contains(&imp.hub_exponent),
            "map.importance",
            "a weight or exponent is outside its documented range",
        )?;
        check(
            imp.world_top_rank >= 1 && imp.world_major_rank >= imp.world_top_rank,
            "map.importance.world_major_rank",
            "must satisfy 1 <= world_top_rank <= world_major_rank",
        )?;
        let p = &self.property;
        let build = |cents: [i64; 2], turns: u32, life: u32| {
            cents[0] >= cents[1] && cents[1] > 0 && turns <= 60 && (1..=60).contains(&life)
        };
        check(
            (0.0..=1.0).contains(&p.resale_share)
                && build(p.lounge.build_cents, p.lounge.build_turns, p.lounge.life_years)
                && build(p.hotel.build_cents, p.hotel.build_turns, p.hotel.life_years)
                && build(p.retail.build_cents, p.retail.build_turns, p.retail.life_years)
                && p.lounge.upkeep_cents_per_month.iter().all(|&c| c >= 0)
                && p.lounge.cents_per_visit >= 0
                && p.hotel.rooms.iter().all(|&r| (1..=5000).contains(&r))
                && p.hotel.room_rate_cents > 0
                && (0.0..=p.hotel.max_occupancy).contains(&p.hotel.occupancy)
                && p.hotel.max_occupancy <= 1.0
                && (0.0..=1.0).contains(&p.hotel.operating_share)
                && p.retail.upkeep_cents_per_month.iter().all(|&c| c >= 0)
                && p.retail.cents_per_passenger >= 0
                && p.naming.fee_cents_per_month > 0
                && (0.0..=2.0).contains(&p.naming.population_exponent)
                && (1..=240).contains(&p.naming.term_turns)
                && (0.0..=1.0).contains(&p.naming.cancel_share)
                && (0.0..=1.0).contains(&p.awareness.naming_target)
                && (0.0..=1.0).contains(&p.awareness.hotel_target)
                && (0.01..=1.0).contains(&p.awareness.grow)
                && (0.01..=1.0).contains(&p.awareness.fade),
            "property",
            "a price, term, share or rate is outside its documented range",
        )?;
        for (name, s) in [
            ("share.business", &self.share.business),
            ("share.leisure", &self.share.leisure),
        ] {
            check(
                (0.0..=5.0).contains(&s.awareness) && (0.0..=5.0).contains(&s.lounge),
                name,
                "awareness and lounge must be within 0..=5",
            )?;
        }
        let e = &self.events;
        let share = |r: [f64; 2]| 0.0 <= r[0] && r[0] <= r[1] && r[1] <= 1.0;
        let closure = |d: &DisruptionRules| {
            (0.0..=0.1).contains(&d.chance)
                && 1 <= d.days[0]
                && d.days[0] <= d.days[1]
                && d.days[1] <= 28
                && share(d.cancel_share)
        };
        check(
            e.frequency_scale.iter().all(|s| (0.0..=5.0).contains(s))
                && e.cancellation_cents_per_passenger >= 0
                && closure(&e.weather)
                && closure(&e.strike)
                && closure(&e.ash)
                && (1.0..=10.0).contains(&e.weather_season_multiplier)
                && (0.0..=90.0).contains(&e.weather_winter_min_lat_deg)
                && (0.0..=e.weather_winter_min_lat_deg).contains(&e.weather_tropics_max_lat_deg)
                && e.ash_radius_km[0] <= e.ash_radius_km[1]
                && e.ash_radius_km[1] <= 3000
                && [&e.epidemic, &e.pandemic]
                    .iter()
                    .all(|p| (0.0..=0.05).contains(&p.chance) && share(p.depth) && (0.01..=1.0).contains(&p.recovery))
                && e.epidemic_end_below_bp <= 10_000
                && (0.0..=0.05).contains(&e.fuel_shock_chance)
                && 0.0 <= e.fuel_shock_rise[0]
                && e.fuel_shock_rise[0] <= e.fuel_shock_rise[1]
                && e.fuel_shock_rise[1] <= 2.0,
            "events",
            "a chance, share, day range or radius is outside its documented range",
        )?;
        let o = &self.operations;
        check(
            (0.0..=1.0).contains(&o.primary_delay_probability)
                && o.primary_delay_median_minutes > 0.0
                && (0.0..=3.0).contains(&o.primary_delay_sigma)
                && o.congestion_multiplier.iter().all(|m| (0.0..=5.0).contains(m))
                && o.primary_delay_probability * o.congestion_multiplier.iter().fold(0.0, |a: f64, b| a.max(*b)) <= 1.0
                && (0.0..=0.1).contains(&o.technical_failure_probability)
                && (0.0..=0.01).contains(&o.technical_failure_per_year),
            "operations",
            "a probability, multiplier or delay is outside its documented range",
        )?;
        check(
            o.on_time_minutes < o.cancel_after_minutes
                && o.en_route_recovery_minutes <= 60
                && o.max_turnaround_buffer_minutes <= 240,
            "operations.cancel_after_minutes",
            "must be above on_time_minutes; max_turnaround_buffer_minutes must be <= 240",
        )?;
        let m = &self.maintenance;
        check(
            (1..=120).contains(&m.c_check_interval_turns)
                && (1..=12).contains(&m.c_check_downtime_turns)
                && m.c_check_downtime_turns < m.c_check_interval_turns
                && m.d_check_interval_turns > m.c_check_interval_turns
                && m.d_check_interval_turns <= 240
                && (1..=12).contains(&m.d_check_downtime_turns)
                && (0.0..=0.2).contains(&m.c_check_cost_share)
                && (0.0..=0.2).contains(&m.d_check_cost_share)
                && m.warning_turns <= 12,
            "maintenance",
            "an interval, downtime or cost share is outside its documented range",
        )?;
        let d = &self.demand;
        check(
            d.min_distance_km >= 0.0 && d.min_distance_km < d.max_distance_km,
            "demand.min_distance_km",
            "must be >= 0 and below max_distance_km",
        )?;
        check(
            d.ramp_up.iter().all(|r| (0.0..=1.0).contains(r)),
            "demand.ramp_up",
            "entries must be within 0..=1",
        )?;
        check(
            d.business.air_share_width_km >= 1.0 && d.leisure.air_share_width_km >= 1.0,
            "demand.*.air_share_width_km",
            "must be >= 1",
        )?;
        check(
            d.business.elasticity <= 0.0 && d.leisure.elasticity <= 0.0,
            "demand.*.elasticity",
            "must be <= 0",
        )?;
        check(
            self.share.business.perceived_bucket < 4 && self.share.leisure.perceived_bucket < 4,
            "share.*.perceived_bucket",
            "must be 0..=3",
        )?;
        check(
            self.outside_option.seats_per_departure >= 1.0
                && self.outside_option.min_weekly_frequency > 0.0
                && self.outside_option.cruise_kmh > 0.0,
            "outside_option",
            "seats_per_departure must be >= 1 and min_weekly_frequency > 0",
        )?;
        check(
            self.fares.ladder.windows(2).all(|w| w[0] < w[1]) && self.fares.ladder[0] > 0.0,
            "fares.ladder",
            "must be positive and strictly increasing",
        )?;
        check(
            self.fares.taper_from_km > 0.0
                && self.fares.tapered_cents_per_km > 0.0
                && self.fares.tapered_cents_per_km <= self.fares.reference_cents_per_km,
            "fares.taper_from_km",
            "taper_from_km must be > 0 and tapered_cents_per_km within 0..=reference_cents_per_km",
        )?;
        check(
            (0.0..=1.0).contains(&self.fares.max_adjustment),
            "fares.max_adjustment",
            "must be within 0..=1",
        )?;
        let [low, high] = self.fares.aircraft_fare_factor_range;
        check(
            (0.1..=1.0).contains(&low) && (1.0..=5.0).contains(&high),
            "fares.aircraft_fare_factor_range",
            "must satisfy 0.1 <= low <= 1.0 <= high <= 5.0",
        )?;
        let b = &self.booking;
        for (name, weights) in [
            ("booking.leisure_period_weights", &b.leisure_period_weights),
            ("booking.business_period_weights", &b.business_period_weights),
        ] {
            let sum: f64 = weights.iter().sum();
            check(
                weights.iter().all(|w| *w >= 0.0) && (sum - 1.0).abs() < 1e-6,
                name,
                "weights must be >= 0 and sum to 1",
            )?;
        }
        check(
            b.open_until_period.iter().all(|p| (1..=4).contains(p)),
            "booking.open_until_period",
            "entries must be 1..=4",
        )?;
        check(
            b.leisure_min_bucket <= b.leisure_max_bucket && b.leisure_max_bucket < 4 && b.business_min_bucket < 4,
            "booking.*_bucket",
            "buckets must be 0..=3 and leisure_min_bucket <= leisure_max_bucket",
        )?;
        check(
            b.no_show_rate.iter().all(|r| (0.0..=0.5).contains(r)),
            "booking.no_show_rate",
            "entries must be within 0..=0.5",
        )?;
        check(
            b.default_overbooking_bp <= b.max_overbooking_bp && b.default_protection_bp <= 10000,
            "booking.default_*_bp",
            "defaults must be within their maxima",
        )?;
        let f = &self.fleet;
        check(
            f.storage_monthly_cents >= 0
                && f.storage_entry_cents >= 0
                && f.reactivation_cents >= 0
                && (1..=6).contains(&f.reactivation_turns),
            "fleet.storage",
            "storage costs must be >= 0 and reactivation_turns within 1..=6",
        )?;
        let [low, high] = b.auto_discount_range;
        check(
            b.premium_ladder[0] > 0.0
                && b.premium_ladder[0] < b.premium_ladder[1]
                && (0.0..=1.0).contains(&low)
                && low <= b.auto_discount_base
                && b.auto_discount_base <= high
                && high <= 1.0
                && (0.0..=5.0).contains(&b.auto_discount_sensitivity)
                && b.low_season_below <= 1.0
                && b.peak_season_above >= 1.0,
            "booking",
            "premium_ladder strictly increasing and > 0; 0 <= auto range low <= auto_discount_base <= high <= 1; \
             auto_discount_sensitivity within 0..=5; low_season_below <= 1 <= peak_season_above",
        )?;
        check(
            self.service_score.brand_window_months >= 1,
            "service_score.brand_window_months",
            "must be >= 1",
        )?;
        check(
            self.fleet.depreciation_years >= 1 && (0.0..=1.0).contains(&self.fleet.residual_share),
            "fleet",
            "depreciation_years must be >= 1 and residual_share within 0..=1",
        )?;
        check(
            (0.0..=1.0).contains(&self.fleet.purchase_deposit_share)
                && (0.0..=1.0).contains(&self.fleet.resale_discount),
            "fleet",
            "purchase_deposit_share and resale_discount must be within 0..=1",
        )?;
        check(
            self.fleet.new_delivery_turns <= 60
                && (1..=40).contains(&self.fleet.used_max_age_years)
                && (0.0..=0.2).contains(&self.fleet.used_rent_decline_per_year)
                && (0.0..=1.0).contains(&self.fleet.used_rent_floor_share)
                && self.fleet.used_delivery_turns <= 12
                && self.fleet.used_lease_delivery_turns <= 12,
            "fleet",
            "a delivery or used-aircraft setting is outside its documented range",
        )?;
        let um = &self.used_market;
        check(
            (1..=20).contains(&um.listings_per_age_year)
                && (1..=24).contains(&um.listing_turns)
                && (0.0..=0.5).contains(&um.price_spread)
                && (0.0..=1.0).contains(&um.check_value_share)
                && um.price_step_cents >= 1
                && um.rent_step_cents >= 1,
            "used_market",
            "a setting is outside its documented range",
        )?;
        let sv = &self.service;
        check(
            sv.base.score <= 1000
                && sv.base.service_cents_per_passenger >= 0
                && sv.base.ancillary_cents_per_passenger >= 0
                && sv.leisure_layout_below_score <= 1000
                && (3..=50).contains(&sv.max_presets)
                && (1..=60).contains(&sv.max_name_chars),
            "service",
            "base score must be within 0..=1000 with costs >= 0, leisure_layout_below_score <= 1000, max_presets within 3..=50 and max_name_chars within 1..=60",
        )?;
        for (i, item) in sv.items.iter().enumerate() {
            let unique_item = sv.items[..i].iter().all(|other| other.key != item.key);
            let unique_levels = item
                .levels
                .iter()
                .enumerate()
                .all(|(j, l)| item.levels[..j].iter().all(|o| o.key != l.key));
            let first_is_zero = item.levels.first().is_some_and(|l| {
                l.score == 0 && l.service_cents_per_passenger == 0 && l.ancillary_cents_per_passenger == 0
            });
            check(
                unique_item && unique_levels && first_is_zero,
                &format!("service.items.{}", item.key),
                "item keys and level keys must be unique, and the first level must add nothing",
            )?;
        }
        for (name, levels) in [
            ("low_cost", &sv.presets.low_cost),
            ("standard", &sv.presets.standard),
            ("premium", &sv.presets.premium),
        ] {
            check(
                sv.check_levels(levels).is_ok(),
                &format!("service.presets.{name}"),
                "names an item or level that [[service.items]] does not have",
            )?;
        }
        check(
            self.service.route_class.regional_max_km < self.service.route_class.continental_max_km,
            "service.route_class",
            "regional_max_km must be below continental_max_km",
        )?;
        check(
            (2..=6).contains(&self.network.max_route_airports),
            "network.max_route_airports",
            "must be within 2..=6",
        )?;
        let c = &self.cabin;
        check(
            c.economy_pitch_in.windows(2).all(|w| w[0] < w[1])
                && c.economy_pitch_in.iter().all(|p| (26..=40).contains(p))
                && c.first_pitch_in >= 30
                && c.business_pitch_narrow_in >= 28
                && c.business_pitch_wide_in >= 28
                && c.premium_economy_pitch_narrow_in >= 28
                && c.premium_economy_pitch_wide_in >= 28,
            "cabin.*_pitch_in",
            "pitches must be >= 28 (economy 26..=40, strictly increasing)",
        )?;
        check(
            (0.0..=5.0).contains(&c.premium_fare_elasticity),
            "cabin.premium_fare_elasticity",
            "premium_fare_elasticity must be within 0..=5",
        )?;
        check(
            (0.0..=1.0).contains(&c.spill_down_share)
                && c.economy_legroom_quality.iter().all(|q| (-0.2..=0.2).contains(q)),
            "cabin.spill_down_share",
            "spill_down_share must be within 0..=1 and legroom quality within -0.2..=0.2",
        )?;
        for class in [RouteClass::Regional, RouteClass::Continental, RouteClass::LongHaul] {
            let (business, leisure) = c.premium_demand(class);
            check(
                c.fare_multipliers(class).iter().all(|m| *m >= 1.0)
                    && [business, leisure]
                        .iter()
                        .all(|s| s.iter().all(|x| *x >= 0.0) && s.iter().sum::<f64>() <= 1.0),
                "cabin.fare_multiplier_* / *_demand_*",
                "fare multipliers must be >= 1 and demand shares >= 0 with a sum <= 1",
            )?;
        }
        let p = &c.presets;
        for preset in [
            &p.business_regional,
            &p.business_continental,
            &p.business_long_haul,
            &p.leisure_regional,
            &p.leisure_continental,
            &p.leisure_long_haul,
        ] {
            check(
                preset.narrow[CabinClass::First.index()] == 0.0
                    && [preset.narrow, preset.wide]
                        .iter()
                        .all(|s| s.iter().all(|x| *x >= 0.0) && s.iter().sum::<f64>() < 1.0),
                "cabin.presets",
                "shares must be >= 0 with a sum < 1, and narrow first must be 0",
            )?;
        }
        let r = &self.retrofit;
        for retrofit in [&r.efficient_engines, &r.long_range_tank, &r.wifi] {
            check(
                retrofit.price_share >= 0.0
                    && retrofit.price_cents >= 0
                    && retrofit.monthly_cents >= 0
                    && retrofit.fuel_burn_factor > 0.0
                    && retrofit.range_factor > 0.0,
                "retrofit",
                "prices must be >= 0 and factors > 0",
            )?;
        }
        check(
            r.downtime_turns <= 12,
            "retrofit.downtime_turns",
            "must be within 0..=12",
        )?;
        check(
            self.finance.bankruptcy_after_negative_turns >= 1,
            "finance.bankruptcy_after_negative_turns",
            "must be >= 1",
        )?;
        let f = &self.finance;
        check(
            (1..=24).contains(&f.sale_listing_turns)
                && (0.0..=1.0).contains(&f.sale_price_share_of_owned_book)
                && f.sale_min_price_cents >= 0,
            "finance.sale_*",
            "sale_listing_turns must be within 1..=24, the price share within 0..=1 and the minimum price >= 0",
        )?;
        let h = &self.hubs;
        check(
            h.min_connection_minutes < h.max_connection_minutes
                && h.max_connection_minutes <= 1440
                && h.max_circuity >= 1.0
                && h.monthly_cost_cents >= 0
                && h.leisure_min_tourism_ratio >= 0.0
                && h.leisure_max_business_index >= 0.0,
            "hubs",
            "connection minutes must satisfy min < max <= 1440, max_circuity >= 1, monthly_cost_cents and the leisure limits >= 0",
        )?;
        check(
            h.long_haul.westbound_min_zone_minutes <= 720
                && [&h.long_haul.westbound_windows, &h.long_haul.overnight_windows]
                    .iter()
                    .all(|w| !w.is_empty() && are_in_order(w.iter().copied())),
            "hubs.long_haul",
            "windows must be in order without overlap and end before 1440, and westbound_min_zone_minutes be <= 720",
        )?;
        check(
            h.schedules.is_valid(),
            "hubs.schedules",
            "windows must be in order without overlap, end before 1440 and give business and leisure flights at least one window each",
        )?;
        let vp = &self.vp;
        check(
            vp.salary_cents_per_aircraft.iter().all(|&c| c >= 0)
                && vp.salary_cents_per_aircraft.windows(2).all(|w| w[0] <= w[1])
                && (0.0..=1.0).contains(&vp.revenue_share_salary_share)
                && vp.revenue_share_bp.iter().all(|&bp| bp <= 10_000),
            "vp",
            "salaries must be >= 0 and rise with skill, revenue_share_salary_share within 0..=1 and revenue shares <= 10000 bp",
        )?;
        let sl = &self.slots;
        check(
            sl.capacity_weekly_movements >= 1
                && sl.start_headroom >= 0.0
                && (0.0..=1.0).contains(&sl.use_threshold)
                && (0.0..=1.0).contains(&sl.new_entrant_pool_share),
            "slots",
            "capacity_weekly_movements must be >= 1, start_headroom >= 0, use_threshold and new_entrant_pool_share within 0..=1",
        )?;
        let [first, second] = sl.season_start_months;
        check(
            (1..=12).contains(&first) && (1..=12).contains(&second) && first < second,
            "slots.season_start_months",
            "must be two months within 1..=12, in increasing order",
        )?;
        let e = &self.economy;
        check(
            e.index_floor > 0.0 && e.index_floor <= 1.0 && e.index_ceiling >= 1.0 && e.cycle_period_months >= 1,
            "economy",
            "index_floor must be within (0, 1], index_ceiling >= 1, cycle_period_months >= 1",
        )?;
        check(
            (-1.0..=1.0).contains(&e.fuel_business_correlation),
            "economy.fuel_business_correlation",
            "must be within -1..=1",
        )?;
        check(
            [e.recession_chance, e.boom_chance]
                .iter()
                .all(|c| (0.0..=0.2).contains(c))
                && e.recession_chance + e.boom_chance <= 0.2
                && [e.recession_depth, e.boom_depth]
                    .iter()
                    .all(|d| (0.0..=0.5).contains(d))
                && (1..=36).contains(&e.shock_build_months)
                && (0.0..=1.0).contains(&e.shock_recovery),
            "economy",
            "shock chances within 0..=0.2 (sum <= 0.2), depths within 0..=0.5, \
             shock_build_months within 1..=36, shock_recovery within 0..=1",
        )?;
        check(
            (0.0..=1.0).contains(&e.region_reversion)
                && (0.0..=0.2).contains(&e.region_sigma)
                && (1..=60).contains(&e.forecast_months)
                && (0.0..=3.0).contains(&e.forecast_band_z)
                && (0.0..=0.2).contains(&e.phase_neutral_band),
            "economy",
            "region_reversion within 0..=1, region_sigma within 0..=0.2, \
             forecast_months within 1..=60, forecast_band_z within 0..=3",
        )?;
        check(
            !e.regions.is_empty()
                && e.regions.len() <= 64
                && e.regions.iter().enumerate().all(|(i, r)| {
                    (0.0..=2.0).contains(&r.world_beta)
                        && (-0.05..=0.05).contains(&r.growth_offset_per_year)
                        && !e.regions[..i].iter().any(|o| o.key == r.key)
                }),
            "economy.regions",
            "1..=64 regions with unique keys, world_beta within 0..=2, \
             growth_offset_per_year within -0.05..=0.05",
        )?;
        Ok(())
    }

    /// Suggested one-way base fare for a distance, before player adjustment:
    /// a base, plus a rate per km up to `taper_from_km` and a lower rate per
    /// km beyond it (long-haul fares grow more slowly with distance).
    ///
    /// # Arguments
    /// * `distance_km` - Great-circle distance between the two airports.
    ///
    /// # Returns
    /// The reference fare in cents, rounded to whole cents.
    pub fn reference_fare_cents(&self, distance_km: f64) -> i64 {
        let f = &self.fares;
        let near = distance_km.min(f.taper_from_km);
        let far = (distance_km - f.taper_from_km).max(0.0);
        f.reference_base_cents + (f.reference_cents_per_km * near + f.tapered_cents_per_km * far).round() as i64
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const RULES_TOML: &str = include_str!("../../../data/rules.toml");

    /// The hub rules of the base data, for the tests of other modules.
    pub(crate) fn hub_rules() -> HubRules {
        Rules::from_toml(RULES_TOML).unwrap().hubs
    }

    #[test]
    fn base_rules_parse_and_validate() {
        let rules = Rules::from_toml(RULES_TOML).unwrap();
        assert_eq!(rules.fares.ladder.len(), 4);
        let f = &rules.fares;
        let expected = f.reference_base_cents + (f.reference_cents_per_km * 1000.0).round() as i64;
        assert_eq!(rules.reference_fare_cents(1000.0), expected);
        // Beyond the taper the fare grows by the lower rate only.
        let far = f.taper_from_km + 1000.0;
        let step = rules.reference_fare_cents(far) - rules.reference_fare_cents(f.taper_from_km);
        assert_eq!(step, (f.tapered_cents_per_km * 1000.0).round() as i64);
    }

    #[test]
    fn rejects_a_falling_fare_ladder() {
        let text = RULES_TOML.replace("ladder = [0.6, 0.8, 1.0, 1.4]", "ladder = [0.6, 0.5, 1.0, 1.4]");
        assert!(matches!(Rules::from_toml(&text), Err(DataError::OutOfRange { .. })));
    }

    #[test]
    fn rejects_unknown_keys() {
        let text = format!("{RULES_TOML}\n[surprise]\nvalue = 1\n");
        assert!(matches!(Rules::from_toml(&text), Err(DataError::Toml { .. })));
    }
}
