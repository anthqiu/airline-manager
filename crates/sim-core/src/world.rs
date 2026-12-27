//! The dynamic world state: everything a save file has to store.
//!
//! Static data (airports, cities, aircraft types, rules, markets) lives in
//! [`GameData`](crate::game_data::GameData) and is not part of the world. All
//! collections are `Vec`s indexed by their ID type, so iteration order is
//! stable. Closed routes and returned aircraft stay in their vectors so IDs
//! never move.

use serde::{Deserialize, Serialize};

use crate::cabin::{AircraftConfig, CabinLayout, Retrofits};
use crate::calendar::GameDate;
use crate::economy::{EconomyState, Volatility};
use crate::hash::StateHash;
use crate::hub_schedule::HubSchedule;
use crate::ids::{AircraftId, AircraftTypeId, AirlineId, AirportId, CityId, RouteId, ServicePresetId};
use crate::maintenance::CheckKind;
use crate::revenue::DiscountMode;
use crate::rules::RouteClassRules;
use crate::schedule::{Direction, RotationLeg, RotationMode};
use crate::service::ServicePresetDef;
use crate::slots::{SeasonKind, SlotState};
use crate::used_market::UsedListingId;

/// Sandbox settings of one game. They can change during play through commands
/// (not yet exposed in M1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldSettings {
    /// Strength of economic swings.
    pub volatility: Volatility,
    /// Whether airlines can go bankrupt.
    pub bankruptcy_enabled: bool,
    /// Demand growth per in-game year. Unit: fraction per year.
    pub demand_growth_per_year: f64,
    /// How often random events happen.
    #[serde(default)]
    pub random_events: crate::events::EventFrequency,
}

/// Kind of route by distance, for the default service preset of new routes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum RouteClass {
    /// Short regional routes, up to `service.route_class.regional_max_km`.
    Regional,
    /// Medium routes such as coast to coast, up to `continental_max_km`.
    Continental,
    /// Long-haul and ocean-crossing routes.
    LongHaul,
}

impl RouteClass {
    /// The class of a route of this length.
    pub fn of(distance_km: u32, rules: &RouteClassRules) -> RouteClass {
        if distance_km <= rules.regional_max_km {
            RouteClass::Regional
        } else if distance_km <= rules.continental_max_km {
            RouteClass::Continental
        } else {
            RouteClass::LongHaul
        }
    }
}

/// An airline's service preset for new routes of each class.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ServiceDefaults {
    /// Preset for regional routes.
    pub regional: ServicePresetId,
    /// Preset for continental routes.
    pub continental: ServicePresetId,
    /// Preset for long-haul routes. Scenario files spell it `long_haul`.
    #[serde(alias = "long_haul")]
    pub long_haul: ServicePresetId,
}

impl ServiceDefaults {
    /// The default preset of a route class.
    pub fn preset(&self, class: RouteClass) -> ServicePresetId {
        match class {
            RouteClass::Regional => self.regional,
            RouteClass::Continental => self.continental,
            RouteClass::LongHaul => self.long_haul,
        }
    }

    /// Changes the default preset of one route class.
    pub fn set(&mut self, class: RouteClass, preset: ServicePresetId) {
        match class {
            RouteClass::Regional => self.regional = preset,
            RouteClass::Continental => self.continental = preset,
            RouteClass::LongHaul => self.long_haul = preset,
        }
    }
}

/// An airline, player or AI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Airline {
    /// Dense ID; equals the airline's index in [`World::airlines`].
    pub id: AirlineId,
    /// Display name (fictional).
    pub name: String,
    /// Main base airport.
    pub home_base: AirportId,
    /// Whether the player controls this airline.
    pub is_player: bool,
    /// Cash on hand. Unit: cents. May be negative.
    pub cash_cents: i64,
    /// Outstanding debt. Unit: cents. Never negative.
    pub debt_cents: i64,
    /// Service preset given to new routes, by route class.
    #[serde(default)]
    pub service_defaults: ServiceDefaults,
    /// Score lost last month to denied boarding and fleet age; subtracted
    /// from every route's preset score. Unit: per mille.
    #[serde(default)]
    pub service_penalty: u16,
    /// Minutes the planner adds to each type's minimum turnaround when it
    /// builds the airline's automatic rotations: fewer trips fit, but delays
    /// spread less. At most `[operations] max_turnaround_buffer_minutes`.
    #[serde(default)]
    pub turnaround_buffer_minutes: u16,
    /// Last month's service score (passenger-weighted over routes, after the
    /// penalty), 0..=1000 (per mille).
    pub service_score: u16,
    /// Rolling average of recent service scores, 0..=1000 (per mille).
    pub brand_score: u16,
    /// Recent monthly service scores, oldest first, at most the brand window long.
    pub service_history: Vec<u16>,
    /// Consecutive turns that ended with negative cash.
    pub negative_cash_turns: u8,
    /// Set once the airline has gone bankrupt; it then stops operating.
    pub bankrupt: bool,
    /// Key of the AI profile (in `ai_profiles.toml`) that runs the airline;
    /// `None` for the player's airline. Omitted from the encoding when
    /// `None`, so worlds without AI airlines hash as they did before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_profile: Option<String>,
    /// The sale listing of a bankrupt AI airline, while it lasts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sale: Option<AirlineSale>,
    /// Set when a bankrupt airline was sold or its listing ran out: it has
    /// no fleet or routes left and only keeps its ID.
    #[serde(default, skip_serializing_if = "is_false")]
    pub dissolved: bool,
    /// Hubs besides the home base where passengers connect, in the order named.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hubs: Vec<AirportId>,
    /// Schedules of the hubs that time their departures, by airport; hubs
    /// not listed use [`HubSchedule::Rolling`].
    #[serde(default, alias = "hub_waves", skip_serializing_if = "Vec::is_empty")]
    pub hub_schedules: Vec<HubTiming>,
    /// Service presets the airline edited or made, in ID order; built-in
    /// presets it did not edit come from the rules (see [`crate::service`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub service_presets: Vec<ServicePresetDef>,
    /// VPs the airline has hired, in role order (see [`crate::vp`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vps: Vec<crate::vp::Vp>,
    /// Lounges, hotels and concessions the airline owns, by airport then
    /// kind (see [`crate::property`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<crate::property::Property>,
    /// Stadium naming rights the airline holds, by city.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub naming_rights: Vec<crate::property::NamingRights>,
    /// Brand awareness in the cities where the airline has marketed itself, by city.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub awareness: Vec<crate::property::CityAwareness>,
}

/// How the planner times flights from a hub (gameplay design doc,
/// "Scheduling": flight waves).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubTiming {
    /// The hub.
    pub airport: AirportId,
    /// Its schedule. Save formats before 12 stored a number of waves here.
    #[serde(alias = "waves")]
    pub schedule: HubSchedule,
}

/// A bankrupt AI airline listed for sale (gameplay design doc, M3 decision:
/// listed for `[airline_sale] listing_turns`, then it disappears).
///
/// The buyer pays the price, takes over the fleet (owned aircraft, leases
/// and orders), reopens the routes that flew when the airline failed, and
/// assumes its debt and its overdraft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AirlineSale {
    /// Asking price. Unit: cents.
    pub price_cents: i64,
    /// Last turn index in which the airline can be bought (inclusive).
    pub until_turn: u32,
    /// Routes that were open when the airline failed, in ID order.
    pub routes: Vec<RouteId>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl Airline {
    /// Quality of one route's product on the 0..1 scale the share model
    /// uses: the mean of the route's service score (its preset score less
    /// the airline's penalty) and the airline's brand score.
    ///
    /// # Arguments
    /// * `preset_score` - Score of the route's service preset, 0..=1000.
    pub fn route_quality(&self, preset_score: u16) -> f64 {
        let service = preset_score.saturating_sub(self.service_penalty);
        (f64::from(service) + f64::from(self.brand_score)) / 2000.0
    }

    /// Whether an AI profile runs the airline.
    pub fn is_ai(&self) -> bool {
        self.ai_profile.is_some()
    }

    /// Whether passengers can connect between this airline's flights at `airport`:
    /// its home base or a hub it named.
    pub fn is_hub(&self, airport: AirportId) -> bool {
        self.home_base == airport || self.hubs.contains(&airport)
    }

    /// The schedule of a hub; [`HubSchedule::Rolling`] for other airports.
    pub fn hub_schedule_at(&self, airport: AirportId) -> HubSchedule {
        if !self.is_hub(airport) {
            return HubSchedule::Rolling;
        }
        self.hub_schedules
            .iter()
            .find(|h| h.airport == airport)
            .map_or(HubSchedule::Rolling, |h| h.schedule)
    }
}

/// How an airline holds an aircraft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Ownership {
    /// Bought outright; depreciates every month.
    Owned {
        /// Current book value. Unit: cents.
        book_value_cents: i64,
    },
    /// Leased for a monthly rent. Every lease is a dry lease: the airline
    /// flies the aircraft with its own crews.
    DryLease {
        /// Rent. Unit: cents per month.
        rent_cents_per_month: i64,
        /// Turn index of the last month of the lease (inclusive).
        lease_end_turn: u32,
    },
}

/// Where an aircraft is in its life with an airline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum AircraftStatus {
    /// Ordered or leased, not yet delivered.
    OnOrder {
        /// Turn index in which the aircraft joins the fleet.
        delivery_turn: u32,
        /// Purchase price still to pay on delivery; 0 for leases. Unit: cents.
        /// Omitted from the encoding when 0, so worlds without purchases hash
        /// as they did before purchases existed.
        #[serde(default, skip_serializing_if = "is_zero")]
        balance_due_cents: i64,
    },
    /// In the fleet and available for flying.
    Active,
    /// In the fleet but in the hangar for a cabin refit or a retrofit.
    Modification {
        /// Turn index in which the aircraft flies again.
        return_turn: u32,
    },
    /// In the fleet but in the hangar for a C or D check.
    Maintenance {
        /// The check.
        check: CheckKind,
        /// Turn index in which the aircraft flies again.
        return_turn: u32,
    },
    /// In the fleet but parked: does not fly, pays storage instead of
    /// overhead, and its check clocks stop.
    Stored {
        /// Turn index in which it was stored.
        since_turn: u32,
        /// Turn index in which it flies again, once reactivation was ordered.
        #[serde(default)]
        return_turn: Option<u32>,
    },
    /// Returned to the lessor or sold; kept only so IDs stay dense.
    Gone,
}

fn is_zero(value: &i64) -> bool {
    *value == 0
}

/// One aircraft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Aircraft {
    /// Dense ID; equals the aircraft's index in [`World::aircraft`].
    pub id: AircraftId,
    /// Operating airline.
    pub airline: AirlineId,
    /// Type.
    pub aircraft_type: AircraftTypeId,
    /// Cabin layout.
    pub cabin: CabinLayout,
    /// Retrofits fitted.
    #[serde(default)]
    pub retrofits: Retrofits,
    /// Owned or leased.
    pub ownership: Ownership,
    /// Age. Unit: months.
    pub age_months: u32,
    /// Delivery status.
    pub status: AircraftStatus,
    /// Whether the player or the planner sets the rotation.
    pub rotation_mode: RotationMode,
    /// Weekly rotation, sorted by departure time. Empty when the aircraft
    /// does not fly (no routes for its type, or not yet delivered).
    pub rotation: Vec<RotationLeg>,
    /// Turn index in which the next C check starts; the aircraft cannot fly
    /// from then until the check is done. See [`crate::maintenance`].
    pub next_c_check_turn: u32,
    /// Turn index in which the next D check starts.
    pub next_d_check_turn: u32,
}

impl Aircraft {
    /// Whether the aircraft can fly in the month with this turn index.
    ///
    /// An aircraft whose next check starts at or before `turn` cannot fly:
    /// stage 4 of that turn moves it into the hangar.
    pub fn is_available_at(&self, turn: u32) -> bool {
        let ready = match self.status {
            AircraftStatus::Active => true,
            AircraftStatus::OnOrder { delivery_turn, .. } => delivery_turn <= turn,
            AircraftStatus::Modification { return_turn } | AircraftStatus::Maintenance { return_turn, .. } => {
                return_turn <= turn
            }
            AircraftStatus::Stored { return_turn, .. } => return_turn.is_some_and(|t| t <= turn),
            AircraftStatus::Gone => false,
        };
        ready && self.next_c_check_turn.min(self.next_d_check_turn) > turn
    }

    /// Whether the aircraft has been delivered and not left the fleet: it
    /// costs rent or depreciation and ages, whether flying or in the hangar.
    pub fn is_in_fleet(&self) -> bool {
        matches!(
            self.status,
            AircraftStatus::Active
                | AircraftStatus::Modification { .. }
                | AircraftStatus::Maintenance { .. }
                | AircraftStatus::Stored { .. }
        )
    }

    /// The configuration (type, cabin layout and retrofits) the aircraft counts as.
    pub fn config(&self) -> AircraftConfig {
        AircraftConfig {
            aircraft_type: self.aircraft_type,
            cabin: self.cabin,
            retrofits: self.retrofits,
        }
    }
}

/// Round trips per week in each slot season, for a seasonal schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SeasonalTrips {
    /// Round trips per week in the summer season (at least 1).
    pub summer: u16,
    /// Round trips per week in the winter season (at least 1).
    pub winter: u16,
}

impl SeasonalTrips {
    /// The round trips flown in a season.
    pub fn in_season(&self, kind: SeasonKind) -> u16 {
        match kind {
            SeasonKind::Summer => self.summer,
            SeasonKind::Winter => self.winter,
        }
    }
}

/// A configuration and how many round trips per week it flies on a route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RouteAssignment {
    /// The aircraft configuration.
    pub config: AircraftConfig,
    /// Round trips per week (at least 1). With a seasonal schedule, the
    /// current season's figure, set at every season start.
    pub weekly_round_trips: u16,
    /// A different frequency for summer and winter, if any. Absent (and
    /// omitted from the encoding) for a year-round schedule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub seasonal: Option<SeasonalTrips>,
    /// Fares on this configuration's flights as a share of the route's
    /// fares, in every cabin; absent means 10000 (the route's fares). Lets
    /// a faster aircraft (Concorde) sell dearer on a route it shares.
    /// Unit: basis points. Range: `fares.aircraft_fare_factor_range`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub fare_factor_bp: Option<u16>,
}

impl RouteAssignment {
    /// A year-round assignment.
    pub fn new(config: AircraftConfig, weekly_round_trips: u16) -> Self {
        Self {
            config,
            weekly_round_trips,
            seasonal: None,
            fare_factor_bp: None,
        }
    }

    /// The fare factor, 10000 when none is set. Unit: basis points.
    pub fn fare_factor_bp(&self) -> u16 {
        self.fare_factor_bp.unwrap_or(10000)
    }

    /// The most round trips per week it flies in any season: what its slots
    /// are held and judged against, so a quieter winter loses no summer slots.
    pub fn peak_weekly_round_trips(&self) -> u16 {
        self.seasonal.map_or(self.weekly_round_trips, |s| {
            s.summer.max(s.winter).max(self.weekly_round_trips)
        })
    }
}

/// A commercial route: an airline flying a list of airports out and back.
///
/// A route with stops `[A, B, C]` flies A-B and B-C outbound, then C-B and
/// B-A back; every pair of stops in flying order is a market it serves
/// (A-B, A-C and B-C outbound). Segments are numbered in round-trip order:
/// `0..n-1` outbound, `n-1..2(n-1)` back, for `n` stops.
///
/// The player sets the configurations that fly the route and their weekly
/// round trips. Aircraft with manual rotations fly some of them; the planner
/// in [`crate::schedule`] gives the rest to automatic aircraft of each configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Route {
    /// Dense ID; equals the route's index in [`World::routes`].
    pub id: RouteId,
    /// Operating airline.
    pub airline: AirlineId,
    /// Airports in outbound order; at least two, no city twice.
    pub stops: Vec<AirportId>,
    /// City served by each stop.
    pub stop_cities: Vec<CityId>,
    /// Great-circle distance of each outbound leg (stop `i` to `i + 1`), rounded. Unit: km.
    pub leg_km: Vec<u32>,
    /// Configurations flying the route; never empty, no configuration twice.
    pub assignments: Vec<RouteAssignment>,
    /// Fare level of each cabin class (first, business, premium economy,
    /// economy) in every market of the route: the share of the suggested
    /// fare of that class charged. Unit: basis points (10000 = suggested).
    pub fare_levels_bp: [u16; 4],
    /// Seats protected for the top fare buckets in manual discount mode;
    /// the discount seat share is its complement. Unit: basis points.
    pub protection_bp: u16,
    /// How the route picks its discount seat share each month. Absent
    /// (manual) in saves made before discount modes existed.
    #[serde(default)]
    pub discount_mode: DiscountMode,
    /// Service on board and on the ground for this route.
    #[serde(default)]
    pub service_preset: ServicePresetId,
    /// Overbooking rate. Unit: basis points.
    pub overbooking_bp: u16,
    /// Whether the route operated before the game started (no ramp-up).
    pub established: bool,
    /// Months the route has operated so far; drives the ramp-up.
    pub months_operated: u32,
    /// Whether the route is open. Closed routes keep their ID.
    pub is_open: bool,
}

impl Route {
    /// First airport.
    pub fn origin(&self) -> AirportId {
        self.stops[0]
    }

    /// Last airport.
    pub fn destination(&self) -> AirportId {
        self.stops[self.stops.len() - 1]
    }

    /// Number of segments of one round trip: `2 * (stops - 1)`.
    pub fn segment_count(&self) -> usize {
        2 * self.leg_km.len()
    }

    /// The stops a segment flies from and to (indices into [`Route::stops`])
    /// and its direction.
    pub fn segment_stops(&self, segment: usize) -> (usize, usize, Direction) {
        let legs = self.leg_km.len();
        if segment < legs {
            (segment, segment + 1, Direction::Out)
        } else {
            let k = segment - legs;
            (legs - k, legs - k - 1, Direction::Back)
        }
    }

    /// The airports a segment flies from and to.
    pub fn segment_airports(&self, segment: usize) -> (AirportId, AirportId) {
        let (from, to, _) = self.segment_stops(segment);
        (self.stops[from], self.stops[to])
    }

    /// Distance of a segment. Unit: km.
    pub fn segment_km(&self, segment: usize) -> u32 {
        let (from, to, _) = self.segment_stops(segment);
        self.leg_km[from.min(to)]
    }

    /// The segment flying from stop `from` to the next stop in `direction`.
    pub fn segment_from(&self, from: usize, direction: Direction) -> usize {
        match direction {
            Direction::Out => from,
            Direction::Back => self.leg_km.len() + (self.leg_km.len() - from),
        }
    }

    /// Distance flown by one round trip's outbound half. Unit: km.
    pub fn flown_km(&self) -> u32 {
        self.leg_km.iter().sum()
    }

    /// The most round trips per week over all configurations in any season.
    pub fn peak_weekly_round_trips(&self) -> u32 {
        self.assignments
            .iter()
            .map(|a| u32::from(a.peak_weekly_round_trips()))
            .sum()
    }

    /// Round trips per week over all configurations.
    pub fn weekly_round_trips(&self) -> u32 {
        self.assignments.iter().map(|a| u32::from(a.weekly_round_trips)).sum()
    }

    /// Whether the route is flown by this configuration.
    pub fn is_flown_by(&self, config: &AircraftConfig) -> bool {
        self.assignments.iter().any(|a| a.config == *config)
    }

    /// Whether the route visits the same airports as `stops`, in either direction.
    pub fn has_stops(&self, stops: &[AirportId]) -> bool {
        self.stops == stops || self.stops.iter().rev().eq(stops.iter())
    }
}

/// The whole dynamic state of a game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct World {
    /// Master seed every random stream derives from.
    pub seed: u64,
    /// The month the next call to [`advance_month`](crate::turn::advance_month) simulates.
    pub date: GameDate,
    /// Sandbox settings.
    pub settings: WorldSettings,
    /// Internal economy.
    pub economy: EconomyState,
    /// Random events in progress this month; see [`crate::events`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<crate::events::WorldEvent>,
    /// All airlines, indexed by [`AirlineId`].
    pub airlines: Vec<Airline>,
    /// All aircraft ever in a fleet, indexed by [`AircraftId`].
    pub aircraft: Vec<Aircraft>,
    /// All routes ever opened, indexed by [`RouteId`].
    pub routes: Vec<Route>,
    /// Slots at coordinated airports; see [`crate::slots`].
    #[serde(default, skip_serializing_if = "SlotState::is_off")]
    pub slots: SlotState,
    /// Used aircraft already bought or leased that would still be on offer,
    /// in ID order; see [`crate::used_market`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub used_aircraft_taken: Vec<UsedListingId>,
}

impl World {
    /// Fingerprints the whole state.
    ///
    /// # Determinism
    /// Hashes the `serde_json` encoding of the world. Field order follows the
    /// struct definitions and every collection is a `Vec`, so the encoding is
    /// the same on every platform; `serde_json` prints floats with the
    /// platform-independent `ryu` algorithm.
    ///
    /// # Panics
    /// Never in practice: serialising plain data structures to JSON cannot fail
    /// (non-finite floats are written as `null`).
    pub fn state_hash(&self) -> StateHash {
        // serde_json only fails on maps with non-string keys or on custom
        // Serialize errors; the world has neither.
        StateHash::of_world_json(&serde_json::to_vec(self).unwrap_or_default())
    }

    /// The airline with this ID, if it exists.
    pub fn airline(&self, id: AirlineId) -> Option<&Airline> {
        self.airlines.get(id.index())
    }

    /// The route with this ID, if it exists.
    pub fn route(&self, id: RouteId) -> Option<&Route> {
        self.routes.get(id.index())
    }

    /// Open routes of one airline, in ID order.
    pub fn open_routes(&self, airline: AirlineId) -> impl Iterator<Item = &Route> {
        self.routes.iter().filter(move |r| r.is_open && r.airline == airline)
    }

    /// Open routes of one airline that serve an airport, in ID order.
    pub fn routes_at(&self, airline: AirlineId, airport: AirportId) -> impl Iterator<Item = &Route> {
        self.open_routes(airline).filter(move |r| r.stops.contains(&airport))
    }

    /// Aircraft of one airline that can fly in the current month, in ID order.
    pub fn available_aircraft(&self, airline: AirlineId) -> impl Iterator<Item = &Aircraft> {
        let turn = self.date.turn_index();
        self.aircraft
            .iter()
            .filter(move |a| a.airline == airline && a.is_available_at(turn))
    }
}
