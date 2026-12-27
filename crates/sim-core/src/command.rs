//! Player and AI commands (turn pipeline stage 1).
//!
//! Every change to the world made by a player or an AI is a [`Command`]. A
//! command is checked by [`validate`] and applied by [`apply`]; both give the
//! same answer for the same world. The UI queues commands during a turn and
//! submits them with [`advance_month`](crate::turn::advance_month), which
//! applies them before simulating the month.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::aircraft_type::AircraftType;
use crate::cabin::{
    AircraftConfig, CabinError, CabinLayout, Retrofits, check_layout, preset_layout, range_km, refit_price_cents,
    retrofit_price_cents, suggested_preset,
};
use crate::finance::{book_value_at_age_cents, lease_rent_at_age_cents};
use crate::game_data::GameData;
use crate::geo::great_circle_km;
use crate::ids::{AircraftId, AircraftTypeId, AirlineId, AirportId, CityId, RouteId, ServicePresetId};
use crate::maintenance::{CheckKind, initial_check_turns};
use crate::revenue::DiscountMode;
use crate::schedule::{RotationError, RotationLeg, RotationMode, check_rotation, plan_airline};
use crate::service::{LevelsError, ServicePresetDef};
use crate::slots::{self, SeasonKind, season_of};
use crate::used_market::{UsedListing, UsedListingId, find_listing, take_listing};
use crate::vp::{self, Vp, VpPlan, VpRole};
use crate::world::{Aircraft, AircraftStatus, HubWaves, Ownership, Route, RouteAssignment, RouteClass, World};

/// A change requested by a player or an AI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    /// Opens a route through a list of airports, flown out and back.
    OpenRoute {
        /// Operating airline.
        airline: AirlineId,
        /// Airports in outbound order: two for a nonstop route, up to the
        /// rules' maximum for a route with stops.
        stops: Vec<AirportId>,
        /// Configurations flying the route and their weekly round trips.
        assignments: Vec<RouteAssignment>,
        /// Fare level of each cabin class (first, business, premium economy,
        /// economy) in basis points of its suggested fare; `None` uses the
        /// suggested fares (10000 each).
        fare_levels_bp: Option<[u16; 4]>,
        /// Service preset; `None` uses the airline's default for the route class.
        #[serde(default)]
        service_preset: Option<ServicePresetId>,
    },
    /// Closes a route.
    CloseRoute {
        /// The route.
        route: RouteId,
    },
    /// Replaces the configurations flying a route and their weekly round
    /// trips. Manual rotations of aircraft whose configuration no longer
    /// flies the route go back to automatic planning.
    SetRouteFleet {
        /// The route.
        route: RouteId,
        /// The new assignments; at least one, no configuration twice.
        assignments: Vec<RouteAssignment>,
    },
    /// Changes the fare level of each cabin class in every market of a route.
    SetFareLevels {
        /// The route.
        route: RouteId,
        /// Fare of each class (first, business, premium economy, economy)
        /// as a share of its suggested fare. Unit: basis points, each within
        /// the allowed band around 10000. Classes the route has no seats in
        /// keep their level for when seats are added.
        fare_levels_bp: [u16; 4],
    },
    /// Changes the seats protected for the top fare buckets and switches
    /// the route to the manual discount mode (the discount seat share is
    /// 10000 minus the protected share).
    SetProtection {
        /// The route.
        route: RouteId,
        /// Protected share. Unit: basis points, 0..=10000.
        protection_bp: u16,
    },
    /// Changes how a route picks its discount seat share each month.
    SetDiscountMode {
        /// The route.
        route: RouteId,
        /// The new mode; seasonal shares within 0..=10000.
        mode: DiscountMode,
    },
    /// Changes a route's overbooking rate.
    SetOverbooking {
        /// The route.
        route: RouteId,
        /// Overbooking rate. Unit: basis points, up to the rules' maximum.
        overbooking_bp: u16,
    },
    /// Changes the service preset of one route.
    SetRouteService {
        /// The route.
        route: RouteId,
        /// The new preset.
        preset: ServicePresetId,
    },
    /// Leases one aircraft at the market rent; it arrives after the lease
    /// delivery delay. Every lease is a dry lease. The player picks a used
    /// one from the market instead ([`Command::LeaseUsedAircraft`]); AI
    /// airlines, VPs and scenario scripts ask for an age.
    LeaseAircraft {
        /// Leasing airline.
        airline: AirlineId,
        /// Type to lease.
        aircraft_type: AircraftTypeId,
        /// Lease term. Unit: turns; at least the rules' minimum.
        term_turns: u32,
        /// 0 for a new aircraft (types in production only), otherwise the age
        /// of a used one within the type's used age range. Unit: years.
        #[serde(default)]
        age_years: u32,
        /// Cabin layout; `None` uses the suggested preset of the type.
        #[serde(default)]
        cabin: Option<CabinLayout>,
        /// Retrofits fitted before delivery, paid as a one-off charge now.
        #[serde(default)]
        retrofits: Retrofits,
    },
    /// Leases an aircraft from the used market at its asking rent
    /// ([`crate::used_market`]); it arrives after the lease delivery delay
    /// and has its first checks when its listing says.
    LeaseUsedAircraft {
        /// Leasing airline.
        airline: AirlineId,
        /// The aircraft; still on offer.
        listing: UsedListingId,
        /// Lease term. Unit: turns; at least the rules' minimum.
        term_turns: u32,
        /// Cabin layout; `None` uses the suggested preset of the type.
        cabin: Option<CabinLayout>,
        /// Retrofits fitted before delivery, paid as a one-off charge now.
        retrofits: Retrofits,
    },
    /// Returns a leased aircraft; early returns pay a penalty.
    ReturnAircraft {
        /// The aircraft.
        aircraft: AircraftId,
    },
    /// Buys one aircraft: new from the manufacturer or used from the market.
    /// A deposit is paid now and the balance on delivery (gameplay design
    /// doc, "Fleet management"). The player picks a used one from the market
    /// instead ([`Command::BuyUsedAircraft`]).
    BuyAircraft {
        /// Buying airline.
        airline: AirlineId,
        /// Type to buy.
        aircraft_type: AircraftTypeId,
        /// 0 to order a new aircraft (types in production only), otherwise the
        /// age of a used one within the type's used age range; a used aircraft
        /// costs its book value at that age and arrives sooner. Unit: years.
        #[serde(default)]
        age_years: u32,
        /// Cabin layout; `None` uses the suggested preset of the type.
        #[serde(default)]
        cabin: Option<CabinLayout>,
        /// Retrofits fitted before delivery; their price is added to the aircraft's.
        #[serde(default)]
        retrofits: Retrofits,
    },
    /// Buys an aircraft from the used market at its asking price
    /// ([`crate::used_market`]), with a deposit now and the balance on
    /// delivery. It has its first checks when its listing says.
    BuyUsedAircraft {
        /// Buying airline.
        airline: AirlineId,
        /// The aircraft; still on offer.
        listing: UsedListingId,
        /// Cabin layout; `None` uses the suggested preset of the type.
        cabin: Option<CabinLayout>,
        /// Retrofits fitted before delivery; their price is added to the aircraft's.
        retrofits: Retrofits,
    },
    /// Sells a delivered owned aircraft at its book value less the resale discount.
    SellAircraft {
        /// The aircraft.
        aircraft: AircraftId,
    },
    /// Sets the fare factor of one configuration on a route, leaving its
    /// frequency alone ([`RouteAssignment::fare_factor_bp`]).
    SetFareFactor {
        /// The route.
        route: RouteId,
        /// A configuration flying it.
        config: AircraftConfig,
        /// The factor; `None` sells at the route's fares. Unit: basis points.
        fare_factor_bp: Option<u16>,
    },
    /// Changes how often random events happen (a sandbox setting), from the
    /// next month's draw.
    SetRandomEvents {
        /// The airline asking: only the player may change world settings.
        airline: AirlineId,
        /// The new setting.
        frequency: crate::events::EventFrequency,
    },
    /// Parks an active aircraft in storage (a quiet season, a recession). It
    /// stops flying and pays storage instead of overhead; rent or
    /// depreciation go on and its check clocks stop. Pays
    /// `fleet.storage_entry_cents` now.
    StoreAircraft {
        /// The aircraft; delivered and not in the hangar.
        aircraft: AircraftId,
    },
    /// Brings a stored aircraft back: it flies again after
    /// `fleet.reactivation_turns` and pays `fleet.reactivation_cents` now.
    ReactivateAircraft {
        /// The aircraft; stored and not already being reactivated.
        aircraft: AircraftId,
    },
    /// Refits an aircraft's cabin and adds retrofits. The aircraft is out of
    /// service for the rules' downtime and becomes another configuration.
    ModifyAircraft {
        /// The aircraft; delivered and not already in the hangar.
        aircraft: AircraftId,
        /// The new cabin layout (the current one to keep it).
        cabin: CabinLayout,
        /// The retrofits after the change; must include every current one.
        retrofits: Retrofits,
    },
    /// Refits the cabin and adds retrofits on every delivered aircraft of one
    /// configuration that is not in the hangar, as [`Command::ModifyAircraft`]
    /// does for one. When no aircraft of the old configuration is left, routes
    /// flying it fly the new one instead (merged with it where both fly a
    /// route), unless the new one lacks the range for the route.
    ModifyConfiguration {
        /// The airline owning or leasing the aircraft.
        airline: AirlineId,
        /// The configuration to change.
        config: AircraftConfig,
        /// The new cabin layout (the current one to keep it).
        cabin: CabinLayout,
        /// The retrofits after the change; must include every current one.
        retrofits: Retrofits,
    },
    /// Changes the service preset an airline gives new routes of one class.
    /// Existing routes keep theirs.
    SetServiceDefault {
        /// The airline.
        airline: AirlineId,
        /// The route class.
        route_class: RouteClass,
        /// The new default preset.
        preset: ServicePresetId,
    },
    /// Gives an aircraft a manual weekly rotation.
    SetRotation {
        /// The aircraft.
        aircraft: AircraftId,
        /// The legs, in any order; see [`check_rotation`] for the constraints.
        legs: Vec<RotationLeg>,
    },
    /// Hands an aircraft's rotation back to the automatic planner.
    SetAutoRotation {
        /// The aircraft.
        aircraft: AircraftId,
    },
    /// Starts an aircraft's next C or D check this turn instead of when it
    /// is due, for example to take it out in the low season. The aircraft
    /// is out of service for the check's downtime from this turn on, and
    /// the check's intervals restart now.
    StartCheck {
        /// The aircraft; delivered and not in the hangar.
        aircraft: AircraftId,
        /// The check to do now.
        check: CheckKind,
    },
    /// Changes the minutes the planner adds to every minimum turnaround in
    /// the airline's automatic rotations.
    SetTurnaroundBuffer {
        /// The airline.
        airline: AirlineId,
        /// Buffer. Unit: minutes, at most the rules' maximum.
        minutes: u16,
    },
    /// Borrows money within the airline's credit limit.
    Borrow {
        /// The airline.
        airline: AirlineId,
        /// Amount. Unit: cents, > 0.
        amount_cents: i64,
    },
    /// Buys a bankrupt AI airline listed for sale: pays its asking price,
    /// takes over its fleet (owned, leased and on order), reopens the routes
    /// it flew when it failed, and assumes its debt and overdraft.
    BuyAirline {
        /// The buying airline.
        airline: AirlineId,
        /// The airline for sale.
        target: AirlineId,
    },
    /// Asks for extra slots at a coordinated airport, allocated at the next
    /// season start (see [`crate::slots`]). Replaces an earlier request; 0 cancels it.
    RequestSlots {
        /// The airline.
        airline: AirlineId,
        /// A coordinated airport.
        airport: AirportId,
        /// Extra slots wanted. Unit: weekly movements.
        weekly_movements: u32,
    },
    /// Hands held slots the schedule does not need back to the airport's pool.
    ReturnSlots {
        /// The airline.
        airline: AirlineId,
        /// A coordinated airport.
        airport: AirportId,
        /// Slots handed back. Unit: weekly movements.
        weekly_movements: u32,
    },
    /// Names an airport a hub, where passengers connect between the
    /// airline's flights (see [`crate::connections`]), or stops using it as
    /// one. The home base is always a hub. Each named hub costs
    /// `hubs.monthly_cost_cents` a month.
    SetHub {
        /// The airline.
        airline: AirlineId,
        /// The airport.
        airport: AirportId,
        /// Whether it is a hub from now on.
        is_hub: bool,
    },
    /// Sets how many daily departure waves the planner times flights from a
    /// hub into (0 = none). Waves make more connections at the hub but
    /// leave aircraft waiting for the next wave.
    SetHubWaves {
        /// The airline.
        airline: AirlineId,
        /// One of its hubs (the home base or a named hub).
        airport: AirportId,
        /// Waves a day, `0..=hubs.max_waves`.
        waves: u8,
    },
    /// Creates a service preset or changes one of the airline's presets
    /// (gameplay design doc, "Service level and automation"). Built-in
    /// presets can be changed too; routes flying the preset change with it.
    SaveServicePreset {
        /// The airline.
        airline: AirlineId,
        /// The preset to change; `None` makes a new one.
        preset: Option<ServicePresetId>,
        /// Name of the airline's own preset, at most `[service]
        /// max_name_chars` characters; ignored for a built-in preset.
        name: String,
        /// Chosen level of each item; items left out use their first level.
        levels: BTreeMap<String, String>,
    },
    /// Deletes one of the airline's own presets, or resets an edited
    /// built-in preset to the rules' version. A preset that routes or route
    /// class defaults use cannot be deleted.
    DeleteServicePreset {
        /// The airline.
        airline: AirlineId,
        /// The preset.
        preset: ServicePresetId,
    },
    /// Hires a VP to run one system from next month, or changes the skill
    /// or pay plan of the one running it (see [`crate::vp`]).
    HireVp {
        /// The airline.
        airline: AirlineId,
        /// The system the VP runs.
        role: VpRole,
        /// Skill level, `1..=vp::MAX_SKILL`.
        skill: u8,
        /// How the VP is paid.
        plan: VpPlan,
    },
    /// Lets the VP of one system go; the player runs it again.
    FireVp {
        /// The airline.
        airline: AirlineId,
        /// The system.
        role: VpRole,
    },
    /// Builds a lounge, hotel or parking/retail concession at an airport the
    /// airline flies from, paying the price now; it opens after the build
    /// time (see [`crate::property`]).
    BuildProperty {
        /// The airline.
        airline: AirlineId,
        /// The airport; one of the airline's open routes must stop there.
        airport: AirportId,
        /// What to build; one of each kind per airport.
        property: crate::property::PropertyKind,
    },
    /// Sells a property (or stops building it) for the resale share of its
    /// book value.
    SellProperty {
        /// The airline.
        airline: AirlineId,
        /// The airport.
        airport: AirportId,
        /// The property.
        property: crate::property::PropertyKind,
    },
    /// Signs a stadium naming rights contract in a city the airline serves,
    /// for `property.naming.term_turns` turns from this month.
    BuyNamingRights {
        /// The airline.
        airline: AirlineId,
        /// The city; large enough to have a stadium, and no other airline's name on it.
        city: CityId,
    },
    /// Ends a naming rights contract early, paying `property.naming.cancel_share`
    /// of the fees still due.
    EndNamingRights {
        /// The airline.
        airline: AirlineId,
        /// The city.
        city: CityId,
    },
    /// Repays debt from cash.
    Repay {
        /// The airline.
        airline: AirlineId,
        /// Amount. Unit: cents, > 0 and at most the debt and the cash.
        amount_cents: i64,
    },
}

/// Why a command was rejected.
///
/// Serialised adjacently tagged (`{ "kind": ..., "detail": ... }`) so
/// variants that wrap a single value can be sent to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum CommandError {
    /// The airline does not exist.
    #[error("unknown airline {0:?}")]
    UnknownAirline(AirlineId),
    /// The airline is bankrupt and cannot act.
    #[error("airline {0:?} is bankrupt")]
    AirlineBankrupt(AirlineId),
    /// The airport does not exist.
    #[error("unknown airport {0:?}")]
    UnknownAirport(AirportId),
    /// The aircraft type does not exist.
    #[error("unknown aircraft type {0:?}")]
    UnknownAircraftType(AircraftTypeId),
    /// The route does not exist or is closed.
    #[error("route {0:?} does not exist or is closed")]
    UnknownRoute(RouteId),
    /// The aircraft does not exist or has left the fleet.
    #[error("aircraft {0:?} does not exist or has left the fleet")]
    UnknownAircraft(AircraftId),
    /// An airport is not linked to any city, so it has no demand.
    #[error("airport {0:?} does not serve a city")]
    AirportWithoutCity(AirportId),
    /// Two stops of the route serve the same city.
    #[error("two stops serve the same city")]
    SameCity,
    /// No pair of the route's stops is a market (too close, too far, or too small).
    #[error("the route serves no market")]
    NotAMarket,
    /// Fewer than two or more than the allowed number of stops.
    #[error("a route needs 2 to {max} airports")]
    StopCount {
        /// Most airports allowed.
        max: u32,
    },
    /// The airline already flies a route through the same airports.
    #[error("the airline already flies route {0:?} through these airports")]
    DuplicateRoute(RouteId),
    /// A leg of the route is longer than a configuration's range.
    #[error("{distance_km} km is beyond the range of {range_km} km")]
    OutOfRange {
        /// Longest leg. Unit: km.
        distance_km: u32,
        /// Range of the configuration. Unit: km.
        range_km: u32,
    },
    /// A route without any configuration.
    #[error("a route needs at least one aircraft configuration")]
    NoAssignments,
    /// The same configuration is listed twice on a route.
    #[error("a configuration is listed twice")]
    DuplicateConfiguration,
    /// A frequency of zero round trips per week.
    #[error("weekly round trips must be at least 1")]
    ZeroFrequency,
    /// After the change the airline's aircraft cannot fly all its routes' round trips.
    #[error("not enough aircraft: {round_trips} weekly round trips of route {route:?} fit no rotation")]
    NotEnoughAircraft {
        /// The first route that cannot be fully flown.
        route: RouteId,
        /// Round trips per week left out.
        round_trips: u32,
    },
    /// A manual rotation breaks a scheduling constraint.
    #[error("invalid rotation: {0}")]
    InvalidRotation(RotationError),
    /// A fare level outside the allowed band around the suggested fare.
    #[error("fare level {fare_level_bp} bp is outside {min_bp}..={max_bp}")]
    FareLevelOutOfBand {
        /// Requested level. Unit: basis points.
        fare_level_bp: u16,
        /// Lowest allowed level. Unit: basis points.
        min_bp: u16,
        /// Highest allowed level. Unit: basis points.
        max_bp: u16,
    },
    /// A percentage outside its valid range.
    #[error("{field:?} must be at most {max_bp} bp")]
    RateOutOfRange {
        /// Which setting.
        field: RateField,
        /// The maximum. Unit: basis points.
        max_bp: u16,
    },
    /// A lease term below the minimum.
    #[error("lease term must be at least {min_turns} turns")]
    LeaseTooShort {
        /// Minimum term. Unit: turns.
        min_turns: u32,
    },
    /// The type is out of production, so it cannot be had new.
    #[error("aircraft type {0:?} is no longer built")]
    NotInProduction(AircraftTypeId),
    /// No used aircraft of the type is offered at that age.
    #[error("used aircraft of this type are offered from {min_years} to {max_years} years old")]
    UsedAgeNotOffered {
        /// Youngest offered. Unit: years.
        min_years: u32,
        /// Oldest offered. Unit: years.
        max_years: u32,
    },
    /// The used aircraft was sold or its listing ended.
    #[error("the used aircraft {0:?} is no longer on offer")]
    ListingGone(UsedListingId),
    /// A cabin layout that does not fit the type.
    #[error("invalid cabin: {0}")]
    InvalidCabin(CabinError),
    /// Retrofits cannot be removed.
    #[error("retrofits cannot be removed")]
    RetrofitRemoved,
    /// A modification that changes nothing.
    #[error("the modification changes nothing")]
    NothingToModify,
    /// The airline has no delivered aircraft of the configuration outside the hangar.
    #[error("no aircraft of this configuration can be modified now")]
    NoAircraftToModify,
    /// Only delivered aircraft that are not in the hangar can be modified.
    #[error("aircraft {0:?} cannot be modified now")]
    NotModifiable(AircraftId),
    /// Only delivered aircraft outside the hangar can start a check.
    #[error("aircraft {0:?} cannot start a check now")]
    NotCheckable(AircraftId),
    /// A turnaround buffer above the rules' maximum.
    #[error("turnaround buffer must be at most {max_minutes} minutes")]
    BufferTooLong {
        /// Largest buffer. Unit: minutes.
        max_minutes: u16,
    },
    /// Only leased, delivered aircraft can be returned.
    #[error("aircraft {0:?} is not a delivered leased aircraft")]
    NotReturnable(AircraftId),
    /// Only delivered owned aircraft can be sold.
    #[error("aircraft {0:?} is not a delivered owned aircraft")]
    NotSellable(AircraftId),
    /// Only active aircraft can be stored.
    #[error("aircraft {0:?} is not an active aircraft")]
    NotStorable(AircraftId),
    /// Only stored aircraft not already coming back can be reactivated.
    #[error("aircraft {0:?} is not in storage")]
    NotStored(AircraftId),
    /// A money amount that is zero, negative or too large.
    #[error("invalid amount: {0:?}")]
    InvalidAmount(AmountProblem),
    /// The airline is not listed for sale.
    #[error("airline {0:?} is not for sale")]
    NotForSale(AirlineId),
    /// A coordinated airport's pool has too few free slots for the schedule.
    #[error("{airport_code} needs {needed} weekly movements; {held} held, {free} free")]
    NoSlots {
        /// The airport.
        airport: AirportId,
        /// Its IATA code, for messages.
        airport_code: String,
        /// Weekly movements the schedule needs there.
        needed: u32,
        /// Slots the airline holds there. Unit: weekly movements.
        held: u32,
        /// Free slots in the pool. Unit: weekly movements.
        free: u32,
    },
    /// The airline already names the most hubs the rules allow.
    #[error("at most {max} hubs besides the home base")]
    TooManyHubs {
        /// Most hubs besides the home base.
        max: u8,
    },
    /// The airport is not one of the airline's hubs.
    #[error("airport {0:?} is not a hub of the airline")]
    NotAHub(AirportId),
    /// More waves than the rules allow.
    #[error("at most {max} waves a day")]
    TooManyWaves {
        /// Most waves a day.
        max: u8,
    },
    /// The home base is always a hub.
    #[error("the home base is always a hub")]
    HomeBaseHub,
    /// The airline has no service preset with this ID.
    #[error("unknown service preset {0:?}")]
    UnknownServicePreset(ServicePresetId),
    /// A service preset names an item or level the rules do not have.
    #[error("unknown service item or level `{0}`")]
    UnknownServiceLevel(String),
    /// The airline has as many presets as the rules allow.
    #[error("at most {max} service presets")]
    TooManyServicePresets {
        /// Most presets, built-in ones included.
        max: u16,
    },
    /// A preset name is empty or too long.
    #[error("a preset name needs 1 to {max} characters")]
    BadPresetName {
        /// Longest name. Unit: characters.
        max: u16,
    },
    /// A VP skill level outside `1..=max`.
    #[error("VP skill must be 1 to {max}")]
    BadVpSkill {
        /// The highest skill level.
        max: u8,
    },
    /// No VP runs this system.
    #[error("no VP runs {0:?}")]
    NoVp(VpRole),
    /// Routes or route class defaults still use the preset.
    #[error("{routes} routes use the preset")]
    ServicePresetInUse {
        /// Open routes flying it.
        routes: u32,
    },
    /// The airport is not coordinated: it needs no slots.
    #[error("airport {0:?} is not coordinated")]
    NotCoordinated(AirportId),
    /// The schedule still needs the slots being handed back.
    #[error("the schedule needs {needed} weekly movements at {airport_code}")]
    SlotsInUse {
        /// The airport.
        airport: AirportId,
        /// Its IATA code, for messages.
        airport_code: String,
        /// Weekly movements the schedule needs there.
        needed: u32,
    },
    /// The city does not exist.
    #[error("unknown city {0:?}")]
    UnknownCity(CityId),
    /// The airline flies no open route through the airport.
    #[error("the airline flies no route through airport {0:?}")]
    AirportNotServed(AirportId),
    /// The airline flies no open route to the city.
    #[error("the airline flies no route to city {0:?}")]
    CityNotServed(CityId),
    /// The airline already has this kind of property at the airport.
    #[error("the airline already has this property at airport {0:?}")]
    PropertyExists(AirportId),
    /// The airline has no such property at the airport.
    #[error("the airline has no such property at airport {0:?}")]
    NoProperty(AirportId),
    /// The city is too small to have a stadium for sale.
    #[error("city {0:?} has no stadium for sale")]
    NoStadium(CityId),
    /// Another airline (or this one) already holds the city's naming rights.
    #[error("airline {holder:?} holds the naming rights in city {city:?}")]
    NamingRightsTaken {
        /// The city.
        city: CityId,
        /// The airline that holds them.
        holder: AirlineId,
    },
    /// The airline holds no naming rights in the city.
    #[error("the airline holds no naming rights in city {0:?}")]
    NoNamingRights(CityId),
    /// The airline does not have the cash a payment needs.
    #[error("needs {needed_cents} cents but only {cash_cents} cents are available")]
    NotEnoughCash {
        /// Payment due now. Unit: cents.
        needed_cents: i64,
        /// Cash on hand. Unit: cents.
        cash_cents: i64,
    },
}

/// The setting a [`CommandError::RateOutOfRange`] refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum RateField {
    /// Protected share of seats.
    Protection,
    /// Overbooking rate.
    Overbooking,
}

/// What is wrong with the amount of a [`CommandError::InvalidAmount`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum AmountProblem {
    /// Zero or negative.
    NotPositive,
    /// More debt than the credit limit allows.
    AboveCreditLimit,
    /// More than the outstanding debt or the cash on hand.
    AboveDebtOrCash,
}

/// A one-off cost or cash movement a command causes, booked in the month's ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Charge {
    /// Marketing for a newly opened route.
    RouteLaunch {
        /// Paying airline.
        airline: AirlineId,
        /// Amount. Unit: cents.
        cents: i64,
    },
    /// Penalty for returning a leased aircraft early.
    LeaseReturnPenalty {
        /// Paying airline.
        airline: AirlineId,
        /// Amount. Unit: cents.
        cents: i64,
    },
    /// Deposit paid from cash when buying an aircraft (a capital payment,
    /// not a cost). [`apply`] already took it from the airline's cash.
    AircraftDeposit {
        /// Paying airline.
        airline: AirlineId,
        /// Amount. Unit: cents.
        cents: i64,
    },
    /// Sale of an owned aircraft. [`apply`] already added the proceeds to
    /// the airline's cash.
    AircraftSale {
        /// Selling airline.
        airline: AirlineId,
        /// Cash received. Unit: cents.
        proceeds_cents: i64,
        /// Book value written off minus the proceeds (a non-cash loss). Unit: cents.
        loss_cents: i64,
    },
    /// Price of a bankrupt airline bought from its listing (a capital
    /// payment, not a cost). [`apply`] already took it from the buyer's cash.
    AirlineAcquisition {
        /// Paying airline.
        airline: AirlineId,
        /// Amount. Unit: cents.
        cents: i64,
    },
    /// Cabin refit or retrofits of an aircraft (or retrofits fitted to a
    /// leased aircraft before delivery), booked as a cost this month.
    AircraftModification {
        /// Paying airline.
        airline: AirlineId,
        /// Amount. Unit: cents.
        cents: i64,
    },
    /// Putting an aircraft into storage or bringing it back.
    AircraftStorage {
        /// Paying airline.
        airline: AirlineId,
        /// Amount. Unit: cents.
        cents: i64,
    },
    /// Price of a property ordered (a capital payment, not a cost). [`apply`]
    /// already took it from the airline's cash.
    PropertyBuilt {
        /// Paying airline.
        airline: AirlineId,
        /// Amount. Unit: cents.
        cents: i64,
    },
    /// Sale of a property. [`apply`] already added the proceeds to the cash.
    PropertySale {
        /// Selling airline.
        airline: AirlineId,
        /// Cash received. Unit: cents.
        proceeds_cents: i64,
        /// Book value written off minus the proceeds (a non-cash loss). Unit: cents.
        loss_cents: i64,
    },
    /// Payment for ending a naming rights contract early, booked as a cost this month.
    NamingRightsEnded {
        /// Paying airline.
        airline: AirlineId,
        /// Amount. Unit: cents.
        cents: i64,
    },
}

/// What applying a command changed beyond the world itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    /// The route a successful [`Command::OpenRoute`] created.
    pub new_route: Option<RouteId>,
    /// The aircraft a successful lease or purchase created.
    pub new_aircraft: Option<AircraftId>,
    /// One-off costs to book this month.
    pub charges: Vec<Charge>,
}

/// The airline a command acts for, or `None` if the route or aircraft it
/// names does not exist.
///
/// Callers that act for one airline (the player's session, an AI) use this to
/// refuse commands aimed at another airline's routes or aircraft.
pub fn acting_airline(world: &World, command: &Command) -> Option<AirlineId> {
    match command {
        Command::OpenRoute { airline, .. }
        | Command::LeaseAircraft { airline, .. }
        | Command::BuyAircraft { airline, .. }
        | Command::LeaseUsedAircraft { airline, .. }
        | Command::BuyUsedAircraft { airline, .. }
        | Command::SetServiceDefault { airline, .. }
        | Command::SetTurnaroundBuffer { airline, .. }
        | Command::ModifyConfiguration { airline, .. }
        | Command::Borrow { airline, .. }
        | Command::BuyAirline { airline, .. }
        | Command::RequestSlots { airline, .. }
        | Command::SetHub { airline, .. }
        | Command::SetHubWaves { airline, .. }
        | Command::SaveServicePreset { airline, .. }
        | Command::DeleteServicePreset { airline, .. }
        | Command::HireVp { airline, .. }
        | Command::SetRandomEvents { airline, .. }
        | Command::FireVp { airline, .. }
        | Command::ReturnSlots { airline, .. }
        | Command::BuildProperty { airline, .. }
        | Command::SellProperty { airline, .. }
        | Command::BuyNamingRights { airline, .. }
        | Command::EndNamingRights { airline, .. }
        | Command::Repay { airline, .. } => Some(*airline),
        Command::CloseRoute { route }
        | Command::SetRouteFleet { route, .. }
        | Command::SetFareLevels { route, .. }
        | Command::SetProtection { route, .. }
        | Command::SetDiscountMode { route, .. }
        | Command::SetFareFactor { route, .. }
        | Command::SetOverbooking { route, .. }
        | Command::SetRouteService { route, .. } => world.route(*route).map(|r| r.airline),
        Command::ReturnAircraft { aircraft }
        | Command::SellAircraft { aircraft }
        | Command::StoreAircraft { aircraft }
        | Command::ReactivateAircraft { aircraft }
        | Command::ModifyAircraft { aircraft, .. }
        | Command::SetRotation { aircraft, .. }
        | Command::StartCheck { aircraft, .. }
        | Command::SetAutoRotation { aircraft } => world.aircraft.get(aircraft.index()).map(|a| a.airline),
    }
}

/// Checks a command without changing the world.
///
/// # Errors
/// The [`CommandError`] [`apply`] would return.
pub fn validate(world: &World, data: &GameData, command: &Command) -> Result<(), CommandError> {
    let mut scratch = world.clone();
    apply(&mut scratch, data, command).map(|_| ())
}

/// Applies a command to the world.
///
/// The world is unchanged when an error is returned.
///
/// # Errors
/// A [`CommandError`] describing the first rule the command breaks.
pub fn apply(world: &mut World, data: &GameData, command: &Command) -> Result<Applied, CommandError> {
    let mut next = world.clone();
    let applied = apply_unchecked(&mut next, data, command)?;
    check_schedule(world, &next, data, command)?;
    if let Some(airline) = acting_airline(&next, command) {
        // A bought airline's routes come with its slots; any it lost while
        // listed are taken from the pools where free, never refused.
        let is_strict = !matches!(command, Command::BuyAirline { .. });
        slots::take_needed(world, &mut next, data, airline, is_strict)?;
    }
    *world = next;
    Ok(applied)
}

/// Opens the routes of a starting network, checking the schedule once at the end.
///
/// The result is the same as applying the commands one by one with [`apply`]
/// before slots are in use, but planning every aircraft once per season
/// instead of once per route keeps large networks quick to load.
///
/// # Arguments
/// * `world` - The world being built; slots are not yet enabled.
/// * `data` - Static game data.
/// * `commands` - One [`Command::OpenRoute`] per starting route.
///
/// # Errors
/// The position in `commands` of the route that breaks a rule, and the rule.
/// `world` is then left half built and must be dropped.
pub(crate) fn open_starting_routes(
    world: &mut World,
    data: &GameData,
    commands: &[Command],
) -> Result<(), (usize, CommandError)> {
    let mut opened = Vec::with_capacity(commands.len());
    for (index, command) in commands.iter().enumerate() {
        let applied = apply_unchecked(world, data, command).map_err(|error| (index, error))?;
        if let Some(id) = applied.new_route {
            world.routes[id.index()].established = true;
            opened.push(id);
        }
    }
    let season = season_of(world.date, data).kind;
    let mut other_season = world.clone();
    for route in &mut other_season.routes {
        route.assignments = in_season(&route.assignments, season.other());
    }
    for airline in world.airlines.iter().map(|a| a.id) {
        for planned in [&*world, &other_season] {
            if let Some((&route, &round_trips)) = plan_airline(planned, data, airline).unscheduled.iter().next() {
                let index = opened.iter().position(|&id| id == route).unwrap_or(0);
                return Err((index, CommandError::NotEnoughAircraft { route, round_trips }));
            }
        }
    }
    Ok(())
}

fn active_airline(world: &World, id: AirlineId) -> Result<(), CommandError> {
    match world.airline(id) {
        None => Err(CommandError::UnknownAirline(id)),
        Some(a) if a.bankrupt => Err(CommandError::AirlineBankrupt(id)),
        Some(_) => Ok(()),
    }
}

/// Checks that the airline has the service preset.
fn check_preset(world: &World, airline: AirlineId, preset: ServicePresetId) -> Result<(), CommandError> {
    match world.airline(airline) {
        Some(a) if a.has_service_preset(preset) => Ok(()),
        _ => Err(CommandError::UnknownServicePreset(preset)),
    }
}

fn open_route_mut(world: &mut World, id: RouteId) -> Result<&mut Route, CommandError> {
    let route = world
        .routes
        .get(id.index())
        .filter(|r| r.is_open)
        .ok_or(CommandError::UnknownRoute(id))?;
    active_airline(world, route.airline)?;
    world.routes.get_mut(id.index()).ok_or(CommandError::UnknownRoute(id))
}

fn check_airport(data: &GameData, id: AirportId) -> Result<(), CommandError> {
    if id.index() < data.airports.len() {
        Ok(())
    } else {
        Err(CommandError::UnknownAirport(id))
    }
}

fn check_type(data: &GameData, id: AircraftTypeId) -> Result<(), CommandError> {
    if id.index() < data.aircraft_types.len() {
        Ok(())
    } else {
        Err(CommandError::UnknownAircraftType(id))
    }
}

/// Checks that an aircraft of `aircraft_type` is offered at `age_years`
/// (0 = new).
fn check_offer(data: &GameData, aircraft_type: AircraftTypeId, age_years: u32) -> Result<(), CommandError> {
    let t = data.aircraft_type(aircraft_type);
    if age_years == 0 {
        return if t.in_production {
            Ok(())
        } else {
            Err(CommandError::NotInProduction(aircraft_type))
        };
    }
    let (min_years, max_years) = used_age_range(t, data);
    if (min_years..=max_years).contains(&age_years) {
        Ok(())
    } else {
        Err(CommandError::UsedAgeNotOffered { min_years, max_years })
    }
}

/// An aircraft an airline can buy or lease now.
struct Offer {
    aircraft_type: AircraftTypeId,
    /// Unit: months; 0 for a new aircraft.
    age_months: u32,
    price_cents: i64,
    rent_cents_per_month: i64,
    /// Turns from delivery to the first C and D checks of an aircraft from
    /// the used market; `None` if its history is unknown.
    checks_in_turns: Option<(u32, u32)>,
}

impl Offer {
    /// An aircraft of a type and age at the book value and the market rent.
    fn of_age(aircraft_type: AircraftTypeId, age_years: u32, data: &GameData) -> Offer {
        let t = data.aircraft_type(aircraft_type);
        let age_months = age_years * 12;
        Offer {
            aircraft_type,
            age_months,
            price_cents: book_value_at_age_cents(t, age_months, &data.rules),
            rent_cents_per_month: lease_rent_at_age_cents(t, age_months, &data.rules),
            checks_in_turns: None,
        }
    }

    /// An aircraft on the used market.
    fn of_listing(world: &World, data: &GameData, id: UsedListingId) -> Result<Offer, CommandError> {
        let listing: UsedListing = find_listing(world, data, id).ok_or(CommandError::ListingGone(id))?;
        Ok(Offer {
            aircraft_type: id.aircraft_type,
            age_months: listing.age_months,
            price_cents: listing.price_cents,
            rent_cents_per_month: listing.rent_cents_per_month,
            checks_in_turns: Some((listing.c_check_in_turns, listing.d_check_in_turns)),
        })
    }

    /// First C and D check turns when it joins the fleet at `delivery_turn`.
    /// A new aircraft starts both intervals on delivery; a used one with an
    /// unknown history is somewhere in them, spread by its ID.
    fn check_turns(&self, id: AircraftId, delivery_turn: u32, data: &GameData) -> (u32, u32) {
        if let Some((c, d)) = self.checks_in_turns {
            return (delivery_turn + c, delivery_turn + d);
        }
        let phase = if self.age_months == 0 { (0, 1) } else { (id.0 % 12, 12) };
        initial_check_turns(self.age_months, phase, delivery_turn, &data.rules.maintenance)
    }

    /// Adds the aircraft to the airline's orders.
    #[allow(clippy::too_many_arguments)]
    fn place_order(
        &self,
        world: &mut World,
        data: &GameData,
        airline: AirlineId,
        cabin: CabinLayout,
        retrofits: Retrofits,
        ownership: Ownership,
        delivery_turn: u32,
        balance_due_cents: i64,
    ) -> AircraftId {
        let id = AircraftId(world.aircraft.len() as u32);
        let (next_c_check_turn, next_d_check_turn) = self.check_turns(id, delivery_turn, data);
        world.aircraft.push(Aircraft {
            id,
            airline,
            aircraft_type: self.aircraft_type,
            cabin,
            retrofits,
            ownership,
            age_months: self.age_months,
            status: AircraftStatus::OnOrder {
                delivery_turn,
                balance_due_cents,
            },
            rotation_mode: RotationMode::Auto,
            rotation: Vec::new(),
            next_c_check_turn,
            next_d_check_turn,
        });
        id
    }
}

fn check_lease_term(term_turns: u32, data: &GameData) -> Result<(), CommandError> {
    let min_turns = data.rules.fleet.dry_lease_min_term_turns;
    if term_turns < min_turns {
        return Err(CommandError::LeaseTooShort { min_turns });
    }
    Ok(())
}

/// Leases an aircraft on offer; retrofits are a one-off charge now.
#[allow(clippy::too_many_arguments)]
fn lease(
    world: &mut World,
    data: &GameData,
    airline: AirlineId,
    offer: &Offer,
    term_turns: u32,
    cabin: Option<CabinLayout>,
    retrofits: Retrofits,
    applied: &mut Applied,
) -> Result<(), CommandError> {
    let cabin = acquisition_cabin(world, data, airline, offer.aircraft_type, cabin)?;
    let modification = retrofit_price_cents(data.aircraft_type(offer.aircraft_type), retrofits, &data.rules);
    check_cash(world, airline, modification)?;
    let delivery_turn = world.date.turn_index() + delivery_turns(true, offer.age_months / 12, data);
    let ownership = Ownership::DryLease {
        rent_cents_per_month: offer.rent_cents_per_month,
        lease_end_turn: delivery_turn + term_turns - 1,
    };
    let id = offer.place_order(world, data, airline, cabin, retrofits, ownership, delivery_turn, 0);
    applied.new_aircraft = Some(id);
    if modification > 0 {
        applied.charges.push(Charge::AircraftModification {
            airline,
            cents: modification,
        });
    }
    Ok(())
}

/// Buys an aircraft on offer: takes the deposit now, leaves the balance for delivery.
fn buy(
    world: &mut World,
    data: &GameData,
    airline: AirlineId,
    offer: &Offer,
    cabin: Option<CabinLayout>,
    retrofits: Retrofits,
    applied: &mut Applied,
) -> Result<(), CommandError> {
    let cabin = acquisition_cabin(world, data, airline, offer.aircraft_type, cabin)?;
    let t = data.aircraft_type(offer.aircraft_type);
    let price = offer.price_cents + retrofit_price_cents(t, retrofits, &data.rules);
    let deposit = purchase_deposit_cents(price, data);
    check_cash(world, airline, deposit)?;
    let delivery_turn = world.date.turn_index() + delivery_turns(false, offer.age_months / 12, data);
    let ownership = Ownership::Owned {
        book_value_cents: price,
    };
    let balance = price - deposit;
    let id = offer.place_order(
        world,
        data,
        airline,
        cabin,
        retrofits,
        ownership,
        delivery_turn,
        balance,
    );
    world.airlines[airline.index()].cash_cents -= deposit;
    applied.new_aircraft = Some(id);
    if deposit > 0 {
        applied.charges.push(Charge::AircraftDeposit {
            airline,
            cents: deposit,
        });
    }
    Ok(())
}

/// Turns from signing to delivery, which depend on the contract and on whether
/// the aircraft is new (age 0). With 0 it can fly in the month of signing.
pub fn delivery_turns(is_lease: bool, age_years: u32, data: &GameData) -> u32 {
    let f = &data.rules.fleet;
    match (age_years, is_lease) {
        (0, _) => f.new_delivery_turns,
        (_, true) => f.used_lease_delivery_turns,
        (_, false) => f.used_delivery_turns,
    }
}

/// Ages of used aircraft of a type on the market: the type's own range,
/// capped by the rules' oldest age. Unit: years. The range may be empty
/// (min > max) when the cap is below the type's youngest used aircraft.
pub fn used_age_range(aircraft_type: &AircraftType, data: &GameData) -> (u32, u32) {
    (
        aircraft_type.used_min_age_years,
        aircraft_type
            .used_max_age_years
            .min(data.rules.fleet.used_max_age_years),
    )
}

/// The cabin an acquisition asks for, or the type's suggested preset layout.
fn acquisition_cabin(
    world: &World,
    data: &GameData,
    airline: AirlineId,
    aircraft_type: AircraftTypeId,
    cabin: Option<CabinLayout>,
) -> Result<CabinLayout, CommandError> {
    let t = data.aircraft_type(aircraft_type);
    let layout = cabin.unwrap_or_else(|| {
        let defaults = world.airlines[airline.index()].service_defaults;
        preset_layout(t, suggested_preset(t, &defaults, &data.rules), &data.rules)
    });
    check_layout(t, &layout, &data.rules).map_err(CommandError::InvalidCabin)?;
    Ok(layout)
}

/// The band of fare levels a route may charge, in basis points of the
/// suggested fare: `(min, max)`.
pub fn fare_level_band(data: &GameData) -> (u16, u16) {
    let adjustment = data.rules.fares.max_adjustment;
    (
        (10000.0 * (1.0 - adjustment)).ceil() as u16,
        (10000.0 * (1.0 + adjustment)).floor() as u16,
    )
}

/// Lowest and highest fare factor of one configuration on a route
/// ([`RouteAssignment::fare_factor_bp`]). Unit: basis points.
pub fn aircraft_fare_factor_band(data: &GameData) -> (u16, u16) {
    let [low, high] = data.rules.fares.aircraft_fare_factor_range;
    ((10000.0 * low).ceil() as u16, (10000.0 * high).floor() as u16)
}

/// Suggested base fare of a market of this length, before the fare level. Unit: cents.
pub fn suggested_fare_cents(distance_km: u32, data: &GameData) -> i64 {
    data.rules.reference_fare_cents(f64::from(distance_km))
}

/// Base fare of a market at a fare level: the suggested fare times the
/// level, rounded to whole cents. Unit: cents.
pub fn market_base_fare_cents(distance_km: u32, fare_level_bp: u16, data: &GameData) -> i64 {
    (suggested_fare_cents(distance_km, data) as f64 * f64::from(fare_level_bp) / 10000.0).round() as i64
}

/// Fares of first, business and premium economy in a market: the base fare
/// at each class's own fare level times the class's multiple for the
/// market's route class (`[cabin]` in `rules.toml`). Unit: cents.
///
/// # Arguments
/// * `distance_km` - Airport-to-airport distance of the market. Unit: km.
/// * `fare_levels_bp` - Fare level of each class (first, business, premium
///   economy, economy). Unit: basis points.
pub fn premium_fares_cents(distance_km: u32, fare_levels_bp: &[u16; 4], data: &GameData) -> [i64; 3] {
    let class = RouteClass::of(distance_km, &data.rules.service.route_class);
    let multipliers = data.rules.cabin.fare_multipliers(class);
    std::array::from_fn(|c| {
        (market_base_fare_cents(distance_km, fare_levels_bp[c], data) as f64 * multipliers[c]).round() as i64
    })
}

fn check_fare_levels(fare_levels_bp: &[u16; 4], data: &GameData) -> Result<(), CommandError> {
    let (min_bp, max_bp) = fare_level_band(data);
    match fare_levels_bp.iter().find(|bp| !(min_bp..=max_bp).contains(bp)) {
        None => Ok(()),
        Some(&fare_level_bp) => Err(CommandError::FareLevelOutOfBand {
            fare_level_bp,
            min_bp,
            max_bp,
        }),
    }
}

/// Checks a route's assignments: at least one, no configuration twice, at
/// least one round trip each, valid cabins and enough range for every leg.
fn check_assignments(data: &GameData, assignments: &[RouteAssignment], leg_km: &[u32]) -> Result<(), CommandError> {
    if assignments.is_empty() {
        return Err(CommandError::NoAssignments);
    }
    let longest = leg_km.iter().copied().max().unwrap_or(0);
    for (i, assignment) in assignments.iter().enumerate() {
        if assignments[..i].iter().any(|a| a.config == assignment.config) {
            return Err(CommandError::DuplicateConfiguration);
        }
        if let Some(factor_bp) = assignment.fare_factor_bp {
            let (min_bp, max_bp) = aircraft_fare_factor_band(data);
            if !(min_bp..=max_bp).contains(&factor_bp) {
                return Err(CommandError::FareLevelOutOfBand {
                    fare_level_bp: factor_bp,
                    min_bp,
                    max_bp,
                });
            }
        }
        if assignment.weekly_round_trips == 0 || assignment.seasonal.is_some_and(|s| s.summer == 0 || s.winter == 0) {
            return Err(CommandError::ZeroFrequency);
        }
        let config = &assignment.config;
        check_type(data, config.aircraft_type)?;
        let t = data.aircraft_type(config.aircraft_type);
        check_layout(t, &config.cabin, &data.rules).map_err(CommandError::InvalidCabin)?;
        let range_km = range_km(t, config.retrofits, &data.rules);
        if longest > range_km {
            return Err(CommandError::OutOfRange {
                distance_km: longest,
                range_km,
            });
        }
    }
    Ok(())
}

/// Range of a configuration. Unit: km.
pub fn config_range_km(config: &AircraftConfig, data: &GameData) -> u32 {
    range_km(data.aircraft_type(config.aircraft_type), config.retrofits, &data.rules)
}

/// The cities and leg distances of a list of stops, checked for a route.
///
/// # Returns
/// The city of every stop and the great-circle distance of every leg, rounded.
///
/// # Errors
/// [`CommandError::StopCount`], [`CommandError::UnknownAirport`],
/// [`CommandError::AirportWithoutCity`], [`CommandError::SameCity`] and
/// [`CommandError::NotAMarket`] when no pair of stops is a market.
pub fn route_geometry(data: &GameData, stops: &[AirportId]) -> Result<(Vec<CityId>, Vec<u32>), CommandError> {
    let max = data.rules.network.max_route_airports;
    if !(2..=max).contains(&stops.len()) {
        return Err(CommandError::StopCount { max: max as u32 });
    }
    let mut cities = Vec::with_capacity(stops.len());
    for &airport in stops {
        if airport.index() >= data.airports.len() {
            return Err(CommandError::UnknownAirport(airport));
        }
        let city = data.airport_city[airport.index()].ok_or(CommandError::AirportWithoutCity(airport))?;
        if cities.contains(&city) {
            return Err(CommandError::SameCity);
        }
        cities.push(city);
    }
    let has_market = (0..cities.len()).any(|i| {
        (i + 1..cities.len())
            .any(|j| data.market_id(cities[i], cities[j]).is_some() && data.market_id(cities[j], cities[i]).is_some())
    });
    if !has_market {
        return Err(CommandError::NotAMarket);
    }
    let leg_km = stops
        .windows(2)
        .map(|w| great_circle_km(data.airport(w[0]).position, data.airport(w[1]).position).round() as u32)
        .collect();
    Ok((cities, leg_km))
}

/// Longest great-circle distance between any two stops: the distance that
/// sets the route class. Unit: km.
pub fn longest_market_km(data: &GameData, stops: &[AirportId]) -> u32 {
    let mut longest = 0u32;
    for (i, &a) in stops.iter().enumerate() {
        for &b in &stops[i + 1..] {
            let km = great_circle_km(data.airport(a).position, data.airport(b).position).round() as u32;
            longest = longest.max(km);
        }
    }
    longest
}

/// Rejects commands after which the planner leaves out round trips it flew
/// before: more weekly round trips of some route that fit no rotation.
fn check_schedule(before: &World, world: &World, data: &GameData, command: &Command) -> Result<(), CommandError> {
    let airline = match command {
        Command::OpenRoute { airline, .. } => *airline,
        Command::SetRouteFleet { route, .. } => world.routes[route.index()].airline,
        Command::ReturnAircraft { aircraft }
        | Command::SellAircraft { aircraft }
        | Command::StoreAircraft { aircraft }
        | Command::SetRotation { aircraft, .. }
        | Command::SetAutoRotation { aircraft } => world.aircraft[aircraft.index()].airline,
        _ => return Ok(()),
    };
    // Trips already left out before the command (aircraft in the hangar for
    // a check, say) do not block it; only trips it leaves out do.
    let mut earlier = None;
    let mut check = |world: &World| {
        let after = plan_airline(world, data, airline).unscheduled;
        if after.is_empty() {
            return Ok(());
        }
        let earlier = earlier.get_or_insert_with(|| plan_airline(before, data, airline).unscheduled);
        match after
            .into_iter()
            .find(|(route, trips)| *trips > earlier.get(route).copied().unwrap_or(0))
        {
            Some((route, round_trips)) => Err(CommandError::NotEnoughAircraft { route, round_trips }),
            None => Ok(()),
        }
    };
    check(world)?;
    // A seasonal schedule must also fit the fleet in the other season.
    let seasonal_route = match command {
        Command::SetRouteFleet { route, .. } => Some(*route),
        // A new route is the last one.
        Command::OpenRoute { .. } => world.routes.last().map(|r| r.id),
        _ => None,
    };
    if let Some(route) = seasonal_route {
        let r = &world.routes[route.index()];
        if r.assignments.iter().any(|a| a.seasonal.is_some()) {
            let other = season_of(world.date, data).kind.other();
            let mut flipped = world.clone();
            for a in &mut flipped.routes[route.index()].assignments {
                if let Some(s) = a.seasonal {
                    a.weekly_round_trips = s.in_season(other);
                }
            }
            check(&flipped)?;
        }
    }
    Ok(())
}

/// The assignments with each seasonal schedule at its frequency in `season`.
fn in_season(assignments: &[RouteAssignment], season: SeasonKind) -> Vec<RouteAssignment> {
    let mut assignments = assignments.to_vec();
    for a in &mut assignments {
        if let Some(s) = a.seasonal {
            a.weekly_round_trips = s.in_season(season);
        }
    }
    assignments
}

/// Puts aircraft whose manual rotation uses a route their configuration
/// does not fly (closed, or no longer assigned) back on automatic planning.
fn reset_stale_rotations(world: &mut World) {
    let World { aircraft, routes, .. } = world;
    for a in aircraft.iter_mut() {
        if a.rotation_mode != RotationMode::Manual {
            continue;
        }
        let config = a.config();
        let stale = a.rotation.iter().any(|l| {
            routes
                .get(l.route.index())
                .is_none_or(|r| !r.is_open || !r.is_flown_by(&config) || usize::from(l.segment) >= r.segment_count())
        });
        if stale {
            a.rotation_mode = RotationMode::Auto;
            a.rotation.clear();
        }
    }
}

/// The aircraft, if it exists, has not left the fleet and its airline can act.
fn fleet_aircraft(world: &World, id: AircraftId) -> Result<&Aircraft, CommandError> {
    let aircraft = world
        .aircraft
        .get(id.index())
        .filter(|a| a.status != AircraftStatus::Gone)
        .ok_or(CommandError::UnknownAircraft(id))?;
    active_airline(world, aircraft.airline)?;
    Ok(aircraft)
}

fn apply_unchecked(world: &mut World, data: &GameData, command: &Command) -> Result<Applied, CommandError> {
    let rules = &data.rules;
    let mut applied = Applied::default();
    match command {
        Command::OpenRoute {
            airline,
            stops,
            assignments,
            fare_levels_bp,
            service_preset,
        } => {
            let airline = *airline;
            active_airline(world, airline)?;
            let (stop_cities, leg_km) = route_geometry(data, stops)?;
            if let Some(existing) = world.open_routes(airline).find(|r| r.has_stops(stops)) {
                return Err(CommandError::DuplicateRoute(existing.id));
            }
            check_assignments(data, assignments, &leg_km)?;
            let fare_levels_bp = fare_levels_bp.unwrap_or([10000; 4]);
            check_fare_levels(&fare_levels_bp, data)?;
            let class = RouteClass::of(longest_market_km(data, stops), &rules.service.route_class);
            if let Some(preset) = service_preset {
                check_preset(world, airline, *preset)?;
            }
            let id = RouteId(world.routes.len() as u32);
            world.routes.push(Route {
                id,
                airline,
                stops: stops.clone(),
                stop_cities,
                leg_km,
                assignments: in_season(assignments, season_of(world.date, data).kind),
                fare_levels_bp,
                protection_bp: rules.booking.default_protection_bp,
                discount_mode: DiscountMode::Auto,
                service_preset: service_preset
                    .unwrap_or_else(|| world.airlines[airline.index()].service_defaults.preset(class)),
                overbooking_bp: rules.booking.default_overbooking_bp,
                established: false,
                months_operated: 0,
                is_open: true,
            });
            applied.new_route = Some(id);
            applied.charges.push(Charge::RouteLaunch {
                airline,
                cents: rules.costs.route_launch_cents,
            });
        }
        Command::CloseRoute { route } => {
            open_route_mut(world, *route)?.is_open = false;
            reset_stale_rotations(world);
        }
        Command::SetRouteFleet { route, assignments } => {
            let r = open_route_mut(world, *route)?;
            check_assignments(data, assignments, &r.leg_km)?;
            let assignments = in_season(assignments, season_of(world.date, data).kind);
            open_route_mut(world, *route)?.assignments = assignments;
            reset_stale_rotations(world);
        }
        Command::SetRandomEvents { airline, frequency } => {
            if world.airline(*airline).is_none_or(|a| a.is_ai()) {
                return Err(CommandError::UnknownAirline(*airline));
            }
            world.settings.random_events = *frequency;
        }
        Command::SetFareFactor {
            route,
            config,
            fare_factor_bp,
        } => {
            let r = open_route_mut(world, *route)?;
            let mut assignments = r.assignments.clone();
            let assignment = assignments
                .iter_mut()
                .find(|a| a.config == *config)
                .ok_or(CommandError::NoAssignments)?;
            assignment.fare_factor_bp = *fare_factor_bp;
            check_assignments(data, &assignments, &r.leg_km)?;
            r.assignments = assignments;
        }
        Command::SetFareLevels { route, fare_levels_bp } => {
            check_fare_levels(fare_levels_bp, data)?;
            open_route_mut(world, *route)?.fare_levels_bp = *fare_levels_bp;
        }
        Command::SetProtection { route, protection_bp } => {
            if *protection_bp > 10000 {
                return Err(CommandError::RateOutOfRange {
                    field: RateField::Protection,
                    max_bp: 10000,
                });
            }
            let r = open_route_mut(world, *route)?;
            r.protection_bp = *protection_bp;
            r.discount_mode = DiscountMode::Manual;
        }
        Command::SetDiscountMode { route, mode } => {
            if let DiscountMode::Seasonal {
                low_bp,
                mid_bp,
                peak_bp,
            } = mode
                && [low_bp, mid_bp, peak_bp].iter().any(|&&v| v > 10000)
            {
                return Err(CommandError::RateOutOfRange {
                    field: RateField::Protection,
                    max_bp: 10000,
                });
            }
            open_route_mut(world, *route)?.discount_mode = *mode;
        }
        Command::SetOverbooking { route, overbooking_bp } => {
            let max_bp = rules.booking.max_overbooking_bp;
            if *overbooking_bp > max_bp {
                return Err(CommandError::RateOutOfRange {
                    field: RateField::Overbooking,
                    max_bp,
                });
            }
            open_route_mut(world, *route)?.overbooking_bp = *overbooking_bp;
        }
        Command::SetRouteService { route, preset } => {
            let airline = open_route_mut(world, *route)?.airline;
            check_preset(world, airline, *preset)?;
            open_route_mut(world, *route)?.service_preset = *preset;
        }
        Command::LeaseAircraft {
            airline,
            aircraft_type,
            term_turns,
            age_years,
            cabin,
            retrofits,
        } => {
            active_airline(world, *airline)?;
            check_type(data, *aircraft_type)?;
            check_lease_term(*term_turns, data)?;
            check_offer(data, *aircraft_type, *age_years)?;
            let offer = Offer::of_age(*aircraft_type, *age_years, data);
            lease(
                world,
                data,
                *airline,
                &offer,
                *term_turns,
                *cabin,
                *retrofits,
                &mut applied,
            )?;
        }
        Command::LeaseUsedAircraft {
            airline,
            listing,
            term_turns,
            cabin,
            retrofits,
        } => {
            active_airline(world, *airline)?;
            check_lease_term(*term_turns, data)?;
            let offer = Offer::of_listing(world, data, *listing)?;
            lease(
                world,
                data,
                *airline,
                &offer,
                *term_turns,
                *cabin,
                *retrofits,
                &mut applied,
            )?;
            take_listing(world, *listing);
        }
        Command::ReturnAircraft { aircraft } => {
            let aircraft = *aircraft;
            let turn = world.date.turn_index();
            let a = fleet_aircraft(world, aircraft)?;
            let (rent, end) = match (a.ownership, a.status) {
                (
                    Ownership::DryLease {
                        rent_cents_per_month,
                        lease_end_turn,
                    },
                    AircraftStatus::Active | AircraftStatus::Stored { return_turn: None, .. },
                ) => (rent_cents_per_month, lease_end_turn),
                _ => return Err(CommandError::NotReturnable(aircraft)),
            };
            // The current month is still flown and paid; the rest of the term is owed.
            let months_left = i64::from(end.saturating_sub(turn));
            let penalty = (months_left as f64 * rent as f64 * rules.fleet.early_return_penalty_share).round() as i64;
            let airline = a.airline;
            let gone = &mut world.aircraft[aircraft.index()];
            gone.status = AircraftStatus::Gone;
            gone.rotation_mode = RotationMode::Auto;
            gone.rotation.clear();
            if penalty > 0 {
                applied.charges.push(Charge::LeaseReturnPenalty {
                    airline,
                    cents: penalty,
                });
            }
        }
        Command::BuyAircraft {
            airline,
            aircraft_type,
            age_years,
            cabin,
            retrofits,
        } => {
            active_airline(world, *airline)?;
            check_type(data, *aircraft_type)?;
            check_offer(data, *aircraft_type, *age_years)?;
            let offer = Offer::of_age(*aircraft_type, *age_years, data);
            buy(world, data, *airline, &offer, *cabin, *retrofits, &mut applied)?;
        }
        Command::BuyUsedAircraft {
            airline,
            listing,
            cabin,
            retrofits,
        } => {
            active_airline(world, *airline)?;
            let offer = Offer::of_listing(world, data, *listing)?;
            buy(world, data, *airline, &offer, *cabin, *retrofits, &mut applied)?;
            take_listing(world, *listing);
        }
        Command::StoreAircraft { aircraft } => {
            let aircraft = *aircraft;
            let turn = world.date.turn_index();
            let a = fleet_aircraft(world, aircraft)?;
            if a.status != AircraftStatus::Active {
                return Err(CommandError::NotStorable(aircraft));
            }
            let airline = a.airline;
            let stored = &mut world.aircraft[aircraft.index()];
            stored.status = AircraftStatus::Stored {
                since_turn: turn,
                return_turn: None,
            };
            stored.rotation_mode = RotationMode::Auto;
            stored.rotation.clear();
            if rules.fleet.storage_entry_cents > 0 {
                applied.charges.push(Charge::AircraftStorage {
                    airline,
                    cents: rules.fleet.storage_entry_cents,
                });
            }
        }
        Command::ReactivateAircraft { aircraft } => {
            let aircraft = *aircraft;
            let turn = world.date.turn_index();
            let a = fleet_aircraft(world, aircraft)?;
            let AircraftStatus::Stored {
                since_turn,
                return_turn: None,
            } = a.status
            else {
                return Err(CommandError::NotStored(aircraft));
            };
            let airline = a.airline;
            world.aircraft[aircraft.index()].status = AircraftStatus::Stored {
                since_turn,
                return_turn: Some(turn + rules.fleet.reactivation_turns),
            };
            if rules.fleet.reactivation_cents > 0 {
                applied.charges.push(Charge::AircraftStorage {
                    airline,
                    cents: rules.fleet.reactivation_cents,
                });
            }
        }
        Command::SellAircraft { aircraft } => {
            let aircraft = *aircraft;
            let a = fleet_aircraft(world, aircraft)?;
            let book_value = match (a.ownership, a.status) {
                (
                    Ownership::Owned { book_value_cents },
                    AircraftStatus::Active | AircraftStatus::Stored { return_turn: None, .. },
                ) => book_value_cents,
                _ => return Err(CommandError::NotSellable(aircraft)),
            };
            let airline = a.airline;
            let proceeds = sale_proceeds_cents(book_value, data);
            let gone = &mut world.aircraft[aircraft.index()];
            gone.status = AircraftStatus::Gone;
            gone.rotation_mode = RotationMode::Auto;
            gone.rotation.clear();
            gone.ownership = Ownership::Owned { book_value_cents: 0 };
            world.airlines[airline.index()].cash_cents += proceeds;
            applied.charges.push(Charge::AircraftSale {
                airline,
                proceeds_cents: proceeds,
                loss_cents: book_value - proceeds,
            });
        }
        Command::ModifyAircraft {
            aircraft,
            cabin,
            retrofits,
        } => {
            let id = *aircraft;
            let cost = modification_cost(world, data, id, cabin, *retrofits)?;
            let airline = world.aircraft[id.index()].airline;
            check_cash(world, airline, cost)?;
            modify(world, data, id, cabin, *retrofits);
            applied
                .charges
                .push(Charge::AircraftModification { airline, cents: cost });
        }
        Command::ModifyConfiguration {
            airline,
            config,
            cabin,
            retrofits,
        } => {
            let airline = *airline;
            active_airline(world, airline)?;
            let ids: Vec<AircraftId> = world
                .aircraft
                .iter()
                .filter(|a| a.airline == airline && a.status == AircraftStatus::Active && a.config() == *config)
                .map(|a| a.id)
                .collect();
            if ids.is_empty() {
                return Err(CommandError::NoAircraftToModify);
            }
            let mut cost = 0;
            for &id in &ids {
                cost += modification_cost(world, data, id, cabin, *retrofits)?;
            }
            check_cash(world, airline, cost)?;
            for &id in &ids {
                modify(world, data, id, cabin, *retrofits);
            }
            let new_config = AircraftConfig {
                aircraft_type: config.aircraft_type,
                cabin: *cabin,
                retrofits: *retrofits,
            };
            let old_left = world
                .aircraft
                .iter()
                .any(|a| a.airline == airline && a.status != AircraftStatus::Gone && a.config() == *config);
            if !old_left {
                move_assignments(world, data, airline, *config, new_config);
            }
            reset_stale_rotations(world);
            applied
                .charges
                .push(Charge::AircraftModification { airline, cents: cost });
        }
        Command::SetRotation { aircraft, legs } => {
            let a = fleet_aircraft(world, *aircraft)?;
            let sorted = check_rotation(world, data, a, legs).map_err(CommandError::InvalidRotation)?;
            let a = &mut world.aircraft[aircraft.index()];
            a.rotation_mode = RotationMode::Manual;
            a.rotation = sorted;
        }
        Command::SetAutoRotation { aircraft } => {
            fleet_aircraft(world, *aircraft)?;
            let a = &mut world.aircraft[aircraft.index()];
            a.rotation_mode = RotationMode::Auto;
            a.rotation.clear();
        }
        Command::StartCheck { aircraft, check } => {
            let turn = world.date.turn_index();
            let a = fleet_aircraft(world, *aircraft)?;
            if a.status != AircraftStatus::Active || !a.is_available_at(turn) {
                return Err(CommandError::NotCheckable(*aircraft));
            }
            let a = &mut world.aircraft[aircraft.index()];
            match check {
                CheckKind::C => a.next_c_check_turn = turn,
                CheckKind::D => a.next_d_check_turn = turn,
            }
        }
        Command::SetTurnaroundBuffer { airline, minutes } => {
            active_airline(world, *airline)?;
            let max_minutes = rules.operations.max_turnaround_buffer_minutes;
            if *minutes > max_minutes {
                return Err(CommandError::BufferTooLong { max_minutes });
            }
            world.airlines[airline.index()].turnaround_buffer_minutes = *minutes;
        }
        Command::SetServiceDefault {
            airline,
            route_class,
            preset,
        } => {
            active_airline(world, *airline)?;
            check_preset(world, *airline, *preset)?;
            world.airlines[airline.index()]
                .service_defaults
                .set(*route_class, *preset);
        }
        Command::SaveServicePreset {
            airline,
            preset,
            name,
            levels,
        } => {
            active_airline(world, *airline)?;
            let sv = &rules.service;
            sv.check_levels(levels).map_err(|e| {
                CommandError::UnknownServiceLevel(match e {
                    LevelsError::UnknownItem(item) => item,
                    LevelsError::UnknownLevel { item, level } => format!("{item}.{level}"),
                })
            })?;
            let a = &mut world.airlines[airline.index()];
            let id = match preset {
                Some(id) => {
                    if !a.has_service_preset(*id) {
                        return Err(CommandError::UnknownServicePreset(*id));
                    }
                    *id
                }
                None => {
                    if a.service_preset_ids().len() >= usize::from(sv.max_presets) {
                        return Err(CommandError::TooManyServicePresets { max: sv.max_presets });
                    }
                    a.next_service_preset_id()
                }
            };
            let name = if id.is_builtin() {
                String::new()
            } else {
                let trimmed = name.trim();
                let chars = trimmed.chars().count();
                if chars == 0 || chars > usize::from(sv.max_name_chars) {
                    return Err(CommandError::BadPresetName { max: sv.max_name_chars });
                }
                trimmed.to_owned()
            };
            let def = ServicePresetDef {
                id,
                name,
                levels: levels.clone(),
            };
            match a.service_presets.binary_search_by_key(&id, |p| p.id) {
                Ok(at) => a.service_presets[at] = def,
                Err(at) => a.service_presets.insert(at, def),
            }
        }
        Command::HireVp {
            airline,
            role,
            skill,
            plan,
        } => {
            active_airline(world, *airline)?;
            if !(1..=vp::MAX_SKILL).contains(skill) {
                return Err(CommandError::BadVpSkill { max: vp::MAX_SKILL });
            }
            let turn = world.date.turn_index();
            let a = &mut world.airlines[airline.index()];
            let hired_turn = a.vp(*role).map_or(turn, |v| v.hired_turn);
            let new = Vp {
                role: *role,
                skill: *skill,
                plan: *plan,
                hired_turn,
            };
            match a.vps.binary_search_by_key(role, |v| v.role) {
                Ok(at) => a.vps[at] = new,
                Err(at) => a.vps.insert(at, new),
            }
        }
        Command::FireVp { airline, role } => {
            active_airline(world, *airline)?;
            let a = &mut world.airlines[airline.index()];
            if a.vp(*role).is_none() {
                return Err(CommandError::NoVp(*role));
            }
            a.vps.retain(|v| v.role != *role);
        }
        Command::DeleteServicePreset { airline, preset } => {
            active_airline(world, *airline)?;
            check_preset(world, *airline, *preset)?;
            if !preset.is_builtin() {
                let routes = world
                    .open_routes(*airline)
                    .filter(|r| r.service_preset == *preset)
                    .count() as u32;
                let defaults = world.airlines[airline.index()].service_defaults;
                let is_default = [RouteClass::Regional, RouteClass::Continental, RouteClass::LongHaul]
                    .into_iter()
                    .any(|c| defaults.preset(c) == *preset);
                if routes > 0 || is_default {
                    return Err(CommandError::ServicePresetInUse { routes });
                }
            }
            world.airlines[airline.index()]
                .service_presets
                .retain(|p| p.id != *preset);
        }
        Command::BuyAirline { airline, target } => {
            let (buyer, target) = (*airline, *target);
            active_airline(world, buyer)?;
            let sale = world
                .airline(target)
                .filter(|t| t.bankrupt && t.id != buyer)
                .and_then(|t| t.sale.clone())
                .ok_or(CommandError::NotForSale(target))?;
            let cash = world.airlines[buyer.index()].cash_cents;
            if cash < sale.price_cents {
                return Err(CommandError::NotEnoughCash {
                    needed_cents: sale.price_cents,
                    cash_cents: cash,
                });
            }
            let seller = &mut world.airlines[target.index()];
            let assumed_cents = seller.debt_cents + (-seller.cash_cents).max(0);
            seller.cash_cents = 0;
            seller.debt_cents = 0;
            seller.sale = None;
            seller.dissolved = true;
            let b = &mut world.airlines[buyer.index()];
            b.cash_cents -= sale.price_cents;
            b.debt_cents += assumed_cents;
            slots::transfer(world, target, buyer);
            for a in world
                .aircraft
                .iter_mut()
                .filter(|a| a.airline == target && a.status != AircraftStatus::Gone)
            {
                a.airline = buyer;
                a.rotation_mode = RotationMode::Auto;
                a.rotation.clear();
            }
            // The seller's own presets come along under new IDs; built-in
            // presets become the buyer's version of them.
            let mut preset_map: BTreeMap<ServicePresetId, ServicePresetId> = BTreeMap::new();
            let seller_presets = world.airlines[target.index()].service_presets.clone();
            for def in seller_presets.into_iter().filter(|p| !p.id.is_builtin()) {
                let used = sale
                    .routes
                    .iter()
                    .any(|r| world.routes[r.index()].service_preset == def.id);
                let b = &mut world.airlines[buyer.index()];
                if !used || b.service_preset_ids().len() >= usize::from(rules.service.max_presets) {
                    continue;
                }
                let id = b.next_service_preset_id();
                b.service_presets.push(ServicePresetDef { id, ..def.clone() });
                preset_map.insert(def.id, id);
            }
            for id in sale.routes {
                let stops = world.routes[id.index()].stops.clone();
                // A route the buyer already flies stays closed: its own keeps the market.
                if world.open_routes(buyer).any(|r| r.has_stops(&stops)) {
                    continue;
                }
                let route = &mut world.routes[id.index()];
                route.airline = buyer;
                route.is_open = true;
                if !route.service_preset.is_builtin() {
                    route.service_preset = preset_map
                        .get(&route.service_preset)
                        .copied()
                        .unwrap_or(ServicePresetId::STANDARD);
                }
            }
            applied.charges.push(Charge::AirlineAcquisition {
                airline: buyer,
                cents: sale.price_cents,
            });
        }
        Command::RequestSlots {
            airline,
            airport,
            weekly_movements,
        } => {
            active_airline(world, *airline)?;
            check_airport(data, *airport)?;
            slots::request(world, data, *airline, *airport, *weekly_movements)?;
        }
        Command::ReturnSlots {
            airline,
            airport,
            weekly_movements,
        } => {
            active_airline(world, *airline)?;
            check_airport(data, *airport)?;
            slots::give_back(world, data, *airline, *airport, *weekly_movements)?;
        }
        Command::SetHub {
            airline,
            airport,
            is_hub,
        } => {
            active_airline(world, *airline)?;
            check_airport(data, *airport)?;
            let a = &mut world.airlines[airline.index()];
            if a.home_base == *airport {
                return Err(CommandError::HomeBaseHub);
            }
            let named = a.hubs.contains(airport);
            if *is_hub && !named {
                let max = rules.hubs.max_extra_hubs;
                if a.hubs.len() >= usize::from(max) {
                    return Err(CommandError::TooManyHubs { max });
                }
                a.hubs.push(*airport);
            } else if !*is_hub {
                a.hubs.retain(|h| h != airport);
                a.hub_waves.retain(|w| w.airport != *airport);
            }
        }
        Command::SetHubWaves {
            airline,
            airport,
            waves,
        } => {
            active_airline(world, *airline)?;
            check_airport(data, *airport)?;
            let max = rules.hubs.max_waves;
            if *waves > max {
                return Err(CommandError::TooManyWaves { max });
            }
            let a = &mut world.airlines[airline.index()];
            if !a.is_hub(*airport) {
                return Err(CommandError::NotAHub(*airport));
            }
            a.hub_waves.retain(|w| w.airport != *airport);
            if *waves > 0 {
                let at = a.hub_waves.partition_point(|w| w.airport < *airport);
                a.hub_waves.insert(
                    at,
                    HubWaves {
                        airport: *airport,
                        waves: *waves,
                    },
                );
            }
        }
        Command::Borrow { airline, amount_cents } => {
            let (airline, amount_cents) = (*airline, *amount_cents);
            active_airline(world, airline)?;
            if amount_cents <= 0 {
                return Err(CommandError::InvalidAmount(AmountProblem::NotPositive));
            }
            let limit = credit_limit_cents(world, data, airline);
            let a = &mut world.airlines[airline.index()];
            if a.debt_cents.saturating_add(amount_cents) > limit {
                return Err(CommandError::InvalidAmount(AmountProblem::AboveCreditLimit));
            }
            a.debt_cents += amount_cents;
            a.cash_cents += amount_cents;
        }
        Command::Repay { airline, amount_cents } => {
            let (airline, amount_cents) = (*airline, *amount_cents);
            active_airline(world, airline)?;
            let a = &mut world.airlines[airline.index()];
            if amount_cents <= 0 || amount_cents > a.debt_cents || amount_cents > a.cash_cents {
                return Err(CommandError::InvalidAmount(if amount_cents <= 0 {
                    AmountProblem::NotPositive
                } else {
                    AmountProblem::AboveDebtOrCash
                }));
            }
            a.debt_cents -= amount_cents;
            a.cash_cents -= amount_cents;
        }
        Command::BuildProperty {
            airline,
            airport,
            property,
        } => {
            let (airline, airport, kind) = (*airline, *airport, *property);
            active_airline(world, airline)?;
            check_airport(data, airport)?;
            if !crate::property::serves_airport(world, airline, airport) {
                return Err(CommandError::AirportNotServed(airport));
            }
            let a = &world.airlines[airline.index()];
            if a.properties.iter().any(|p| p.airport == airport && p.kind == kind) {
                return Err(CommandError::PropertyExists(airport));
            }
            let cost = crate::property::build_cost_cents(kind, data.airport(airport), &data.rules);
            check_cash(world, airline, cost)?;
            let turn = world.date.turn_index();
            let a = &mut world.airlines[airline.index()];
            a.cash_cents -= cost;
            a.properties.push(crate::property::Property {
                kind,
                airport,
                opens_turn: turn + crate::property::build_turns(kind, &data.rules),
                cost_cents: cost,
                book_value_cents: cost,
            });
            a.properties.sort_by_key(|p| (p.airport, p.kind));
            applied.charges.push(Charge::PropertyBuilt { airline, cents: cost });
        }
        Command::SellProperty {
            airline,
            airport,
            property,
        } => {
            let (airline, airport, kind) = (*airline, *airport, *property);
            active_airline(world, airline)?;
            let a = &mut world.airlines[airline.index()];
            let index = a
                .properties
                .iter()
                .position(|p| p.airport == airport && p.kind == kind)
                .ok_or(CommandError::NoProperty(airport))?;
            let sold = a.properties.remove(index);
            let proceeds = crate::property::sale_proceeds_cents(&sold, &data.rules);
            a.cash_cents += proceeds;
            applied.charges.push(Charge::PropertySale {
                airline,
                proceeds_cents: proceeds,
                loss_cents: sold.book_value_cents - proceeds,
            });
        }
        Command::BuyNamingRights { airline, city } => {
            let (airline, city) = (*airline, *city);
            active_airline(world, airline)?;
            if city.index() >= data.cities.len() {
                return Err(CommandError::UnknownCity(city));
            }
            let c = data.city(city);
            if !crate::property::has_stadium(c, &data.rules) {
                return Err(CommandError::NoStadium(city));
            }
            if let Some(holder) = crate::property::naming_holder(world, city) {
                return Err(CommandError::NamingRightsTaken { city, holder });
            }
            if !crate::property::serves_city(world, data, airline, city) {
                return Err(CommandError::CityNotServed(city));
            }
            let turn = world.date.turn_index();
            let a = &mut world.airlines[airline.index()];
            a.naming_rights.push(crate::property::NamingRights {
                city,
                until_turn: turn + data.rules.property.naming.term_turns - 1,
                fee_cents_per_month: crate::property::naming_fee_cents(c, &data.rules),
            });
            a.naming_rights.sort_by_key(|n| n.city);
        }
        Command::EndNamingRights { airline, city } => {
            let (airline, city) = (*airline, *city);
            active_airline(world, airline)?;
            let turn = world.date.turn_index();
            let a = &mut world.airlines[airline.index()];
            let index = a
                .naming_rights
                .iter()
                .position(|n| n.city == city)
                .ok_or(CommandError::NoNamingRights(city))?;
            let ended = a.naming_rights.remove(index);
            // Booked as a cost this month, which takes it from the cash.
            let cents = crate::property::cancel_cost_cents(&ended, turn, &data.rules);
            if cents > 0 {
                applied.charges.push(Charge::NamingRightsEnded { airline, cents });
            }
        }
    }
    Ok(applied)
}

/// Checks a modification of one aircraft and prices it.
///
/// # Errors
/// [`CommandError`] if the aircraft cannot be modified now, the layout does
/// not fit, a retrofit would be removed or nothing changes.
fn modification_cost(
    world: &World,
    data: &GameData,
    id: AircraftId,
    cabin: &CabinLayout,
    retrofits: Retrofits,
) -> Result<i64, CommandError> {
    let a = fleet_aircraft(world, id)?;
    if a.status != AircraftStatus::Active {
        return Err(CommandError::NotModifiable(id));
    }
    if !retrofits.contains(a.retrofits) {
        return Err(CommandError::RetrofitRemoved);
    }
    let t = data.aircraft_type(a.aircraft_type);
    check_layout(t, cabin, &data.rules).map_err(CommandError::InvalidCabin)?;
    if *cabin == a.cabin && retrofits.added_to(a.retrofits).is_empty() {
        return Err(CommandError::NothingToModify);
    }
    Ok(modification_price_cents(t, a, cabin, retrofits, data))
}

/// Fails with [`CommandError::NotEnoughCash`] unless the airline has `cents` in cash.
fn check_cash(world: &World, airline: AirlineId, cents: i64) -> Result<(), CommandError> {
    let cash_cents = world.airlines[airline.index()].cash_cents;
    if cents > cash_cents {
        Err(CommandError::NotEnoughCash {
            needed_cents: cents,
            cash_cents,
        })
    } else {
        Ok(())
    }
}

/// Gives an aircraft its new cabin and retrofits, sends it to the hangar for
/// `[retrofit] downtime_turns` (none when 0: it flies the new configuration
/// from the next turn) and puts it back on automatic planning.
fn modify(world: &mut World, data: &GameData, id: AircraftId, cabin: &CabinLayout, retrofits: Retrofits) {
    let return_turn = world.date.turn_index() + data.rules.retrofit.downtime_turns;
    let now = world.date.turn_index();
    let a = &mut world.aircraft[id.index()];
    a.cabin = *cabin;
    a.retrofits = retrofits;
    if return_turn > now {
        a.status = AircraftStatus::Modification { return_turn };
    }
    a.rotation_mode = RotationMode::Auto;
    a.rotation.clear();
}

/// Moves an airline's route assignments from one configuration to another,
/// adding the weekly round trips to the new one where a route already flies
/// it. Routes beyond the new configuration's range keep the old one.
fn move_assignments(world: &mut World, data: &GameData, airline: AirlineId, from: AircraftConfig, to: AircraftConfig) {
    let range = config_range_km(&to, data);
    for route in world.routes.iter_mut().filter(|r| r.is_open && r.airline == airline) {
        if route.leg_km.iter().any(|&km| km > range) {
            continue;
        }
        let Some(old) = route.assignments.iter().position(|a| a.config == from) else {
            continue;
        };
        let trips = route.assignments[old].weekly_round_trips;
        match route.assignments.iter().position(|a| a.config == to) {
            Some(new) => {
                let merged = &mut route.assignments[new].weekly_round_trips;
                *merged = merged.saturating_add(trips);
                route.assignments.remove(old);
            }
            None => route.assignments[old].config = to,
        }
    }
}

/// Price of modifying an aircraft to a cabin layout and retrofits: the
/// cabin refit if the layout changes, plus the retrofits it does not have
/// yet. Unit: cents.
pub fn modification_price_cents(
    aircraft_type: &AircraftType,
    aircraft: &Aircraft,
    cabin: &CabinLayout,
    retrofits: Retrofits,
    data: &GameData,
) -> i64 {
    let refit = if *cabin != aircraft.cabin {
        refit_price_cents(aircraft_type, cabin, &data.rules)
    } else {
        0
    };
    refit + retrofit_price_cents(aircraft_type, retrofits.added_to(aircraft.retrofits), &data.rules)
}

/// Deposit paid when ordering a new aircraft at this list price: the rules'
/// deposit share, rounded to whole cents.
pub fn purchase_deposit_cents(list_price_cents: i64, data: &GameData) -> i64 {
    (list_price_cents as f64 * data.rules.fleet.purchase_deposit_share).round() as i64
}

/// Cash an owned aircraft with this book value sells for: the book value
/// less the rules' resale discount, rounded to whole cents.
pub fn sale_proceeds_cents(book_value_cents: i64, data: &GameData) -> i64 {
    (book_value_cents as f64 * (1.0 - data.rules.fleet.resale_discount)).round() as i64
}

/// Most debt an airline may carry: a base credit line plus a share of its
/// owned aircraft's and airport property's book value.
pub fn credit_limit_cents(world: &World, data: &GameData, airline: AirlineId) -> i64 {
    let property_value: i64 = world
        .airline(airline)
        .map_or(0, |a| a.properties.iter().map(|p| p.book_value_cents).sum());
    let owned_value: i64 = property_value
        + world
            .aircraft
            .iter()
            .filter(|a| a.airline == airline && a.is_in_fleet())
            .map(|a| match a.ownership {
                Ownership::Owned { book_value_cents } => book_value_cents,
                Ownership::DryLease { .. } => 0,
            })
            .sum::<i64>();
    let finance = &data.rules.finance;
    finance.base_credit_cents + (owned_value as f64 * finance.loan_to_value).floor() as i64
}
