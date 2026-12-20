//! The dynamic world state: everything a save file has to store.
//!
//! Static data (airports, cities, aircraft types, rules, markets) lives in
//! [`GameData`](crate::game_data::GameData) and is not part of the world. All
//! collections are `Vec`s indexed by their ID type, so iteration order is
//! stable. Closed routes and returned aircraft stay in their vectors so IDs
//! never move.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::calendar::GameDate;
use crate::economy::{EconomyState, Volatility};
use crate::hash::StateHash;
use crate::ids::{AircraftId, AircraftTypeId, AirlineId, AirportId, CityId, MarketId, RouteId};
use crate::rules::{RouteClassRules, ServicePresetRules, ServicePresets};
use crate::schedule::{RotationLeg, RotationMode};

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
}

/// A service preset applied to every route of an airline (gameplay design
/// doc, "Service level and automation"). Each route has its own preset.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum ServicePreset {
    /// No frills, paid extras.
    LowCost,
    /// The usual full-service economy product.
    #[default]
    Standard,
    /// Generous service, few extras sold.
    Premium,
}

impl ServicePreset {
    /// The preset's numbers from the rules.
    pub fn rules(self, presets: &ServicePresets) -> &ServicePresetRules {
        match self {
            ServicePreset::LowCost => &presets.low_cost,
            ServicePreset::Standard => &presets.standard,
            ServicePreset::Premium => &presets.premium,
        }
    }
}

/// Kind of route by distance, for the default service preset of new routes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
    pub regional: ServicePreset,
    /// Preset for continental routes.
    pub continental: ServicePreset,
    /// Preset for long-haul routes. Scenario files spell it `long_haul`.
    #[serde(alias = "long_haul")]
    pub long_haul: ServicePreset,
}

impl ServiceDefaults {
    /// The default preset of a route class.
    pub fn preset(&self, class: RouteClass) -> ServicePreset {
        match class {
            RouteClass::Regional => self.regional,
            RouteClass::Continental => self.continental,
            RouteClass::LongHaul => self.long_haul,
        }
    }

    /// Changes the default preset of one route class.
    pub fn set(&mut self, class: RouteClass, preset: ServicePreset) {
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
    /// Dry-leased for a monthly rent.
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
}

impl Aircraft {
    /// Whether the aircraft can fly in the month with this turn index.
    pub fn is_available_at(&self, turn: u32) -> bool {
        match self.status {
            AircraftStatus::Active => true,
            AircraftStatus::OnOrder { delivery_turn, .. } => delivery_turn <= turn,
            AircraftStatus::Gone => false,
        }
    }
}

/// A commercial route: an airline flying between two airports in both directions.
///
/// The player sets the weekly round trips and the aircraft type. Aircraft
/// with manual rotations fly some of them; the planner in
/// [`crate::schedule`] gives the rest to automatic aircraft of that type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Route {
    /// Dense ID; equals the route's index in [`World::routes`].
    pub id: RouteId,
    /// Operating airline.
    pub airline: AirlineId,
    /// First airport; "outbound" flights leave from here.
    pub origin: AirportId,
    /// Second airport.
    pub destination: AirportId,
    /// City served by `origin`.
    pub origin_city: CityId,
    /// City served by `destination`.
    pub destination_city: CityId,
    /// Market of outbound passengers (origin city to destination city).
    pub market_out: MarketId,
    /// Market of inbound passengers.
    pub market_back: MarketId,
    /// Great-circle distance between the airports, rounded. Unit: km.
    pub distance_km: u32,
    /// Aircraft type flying the route.
    pub aircraft_type: AircraftTypeId,
    /// Round trips per week the airline wants to fly (the target for the planner).
    pub weekly_round_trips: u16,
    /// Economy base fare (bucket multiplier 1.0). Unit: cents.
    pub base_fare_cents: i64,
    /// Seats protected for the top fare buckets. Unit: basis points.
    pub protection_bp: u16,
    /// Service on board and on the ground for this route.
    #[serde(default)]
    pub service_preset: ServicePreset,
    /// Overbooking rate. Unit: basis points.
    pub overbooking_bp: u16,
    /// Whether the route operated before the game started (no ramp-up).
    pub established: bool,
    /// Months the route has operated so far; drives the ramp-up.
    pub months_operated: u32,
    /// Whether the route is open. Closed routes keep their ID.
    pub is_open: bool,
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
    /// All airlines, indexed by [`AirlineId`].
    pub airlines: Vec<Airline>,
    /// All aircraft ever in a fleet, indexed by [`AircraftId`].
    pub aircraft: Vec<Aircraft>,
    /// All routes ever opened, indexed by [`RouteId`].
    pub routes: Vec<Route>,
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
        let mut hasher = Sha256::new();
        hasher.update(b"airline-manager/world/v1");
        // serde_json only fails on maps with non-string keys or on custom
        // Serialize errors; the world has neither.
        if let Ok(bytes) = serde_json::to_vec(self) {
            hasher.update(bytes);
        }
        StateHash(hasher.finalize().into())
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

    /// Aircraft of one airline that can fly in the current month, in ID order.
    pub fn available_aircraft(&self, airline: AirlineId) -> impl Iterator<Item = &Aircraft> {
        let turn = self.date.turn_index();
        self.aircraft
            .iter()
            .filter(move |a| a.airline == airline && a.is_available_at(turn))
    }
}
