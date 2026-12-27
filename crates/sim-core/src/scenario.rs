//! Scenarios: the starting position of a game and optional scripted commands.
//!
//! A scenario file (`data/scenarios/*.toml`) names airports and aircraft types
//! by their codes. [`Scenario::build_world`] turns it into a [`World`];
//! [`Scenario::commands_for_turn`] turns its script into [`Command`]s, which
//! lets headless runs exercise player actions without a UI or an AI.

use serde::Deserialize;
use thiserror::Error;

use crate::aircraft_type::AircraftType;
use crate::cabin::{
    AircraftConfig, CabinLayout, LayoutPreset, LayoutPurpose, Retrofits, preset_layout, suggested_preset,
};
use crate::calendar::GameDate;
use crate::command::{Command, CommandError, apply, open_starting_routes};
use crate::economy::{EconomyState, Volatility};
use crate::error::DataError;
use crate::finance::{book_value_at_age_cents, lease_rent_at_age_cents};
use crate::game_data::GameData;
use crate::hub_schedule::HubSchedule;
use crate::ids::{AircraftId, AircraftTypeId, AirlineId, AirportId, RouteId, ServicePresetId};
use crate::maintenance::initial_check_turns;
use crate::property::{Property, PropertyKind, build_cost_cents, monthly_depreciation_cents, serves_airport};
use crate::rules::Rules;
use crate::schedule::RotationMode;
use crate::slots::{self, SlotState};
use crate::world::{
    Aircraft, AircraftStatus, Airline, Ownership, RouteAssignment, RouteClass, SeasonalTrips, ServiceDefaults, World,
    WorldSettings,
};

/// A scenario file.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    /// Display name.
    pub name: String,
    /// What the scenario is for.
    pub description: String,
    /// Default master seed; a run may override it.
    pub seed: u64,
    /// Strength of economic swings.
    #[serde(default)]
    pub volatility: Volatility,
    /// How often random events happen.
    #[serde(default)]
    pub random_events: crate::events::EventFrequency,
    /// Whether the airline can go bankrupt.
    pub bankruptcy_enabled: bool,
    /// Whether a new game may replace the home base and the airline name.
    /// Only scenarios without starting routes may allow it, because
    /// starting routes are tied to their airports.
    #[serde(default)]
    pub custom_start: bool,
    /// AI airlines founded when the game starts, 0..=20; a new game may
    /// choose another number. The AI crate founds them after the world is
    /// built. Optional; 0 when absent.
    #[serde(default)]
    pub ai_airlines: u8,
    /// The player airline.
    pub airline: ScenarioAirline,
    /// Starting fleet. May be omitted: the player then acquires the first aircraft.
    #[serde(default)]
    pub fleet: Vec<ScenarioFleetEntry>,
    /// Hubs of the starting network, the home base included if it has
    /// a schedule. May be omitted.
    #[serde(default)]
    pub hubs: Vec<ScenarioHub>,
    /// Airport property the airline owns at the start. May be omitted.
    #[serde(default)]
    pub properties: Vec<ScenarioProperty>,
    /// Routes flown from the first month (established, no ramp-up). May be omitted.
    #[serde(default)]
    pub routes: Vec<ScenarioRoute>,
    /// Scripted actions.
    #[serde(default)]
    pub script: Vec<ScriptEntry>,
}

/// The player airline of a scenario.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioAirline {
    /// Display name (fictional).
    pub name: String,
    /// IATA code of the home base.
    pub home_base: String,
    /// Starting cash. Unit: cents.
    pub cash_cents: i64,
    /// Starting debt. Unit: cents.
    pub debt_cents: i64,
    /// Service preset of new routes by route class.
    pub service_defaults: ServiceDefaults,
    /// Minutes added to every minimum turnaround by the planner. Unit:
    /// minutes. Optional; 0 when absent.
    #[serde(default)]
    pub turnaround_buffer_minutes: u16,
}

/// Starting ownership of a fleet entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioOwnership {
    /// Owned outright.
    Owned,
    /// Dry-leased at the type's market rent.
    DryLease,
}

/// A hub of the starting network.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioHub {
    /// IATA code. The home base is always a hub; list it only to give it a schedule.
    pub airport: String,
    /// How its departures are timed.
    #[serde(default)]
    pub schedule: HubSchedule,
}

/// Airport property owned, and already open, when the game starts.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioProperty {
    /// IATA code; one of the starting routes must stop there.
    pub airport: String,
    /// What is there; at most one of each kind per airport.
    pub kinds: Vec<PropertyKind>,
    /// Months since it opened, which its book value has depreciated for. Unit: months.
    #[serde(default)]
    pub age_months: u32,
}

/// A retrofit of a starting fleet entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioRetrofit {
    /// [`Retrofits::efficient_engines`].
    EfficientEngines,
    /// [`Retrofits::long_range_tank`].
    LongRangeTank,
    /// [`Retrofits::wifi`].
    Wifi,
}

/// A group of identical aircraft in the starting fleet.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioFleetEntry {
    /// Type code.
    pub aircraft_type: String,
    /// Number of aircraft.
    pub count: u32,
    /// Owned or leased.
    pub ownership: ScenarioOwnership,
    /// Age at the start. Unit: months.
    pub age_months: u32,
    /// Lease months left at the start (leases only). Unit: turns.
    #[serde(default)]
    pub lease_turns_remaining: u32,
    /// Purpose of the cabin layout preset; omitted means the type's suggested one.
    #[serde(default)]
    pub layout_purpose: Option<LayoutPurpose>,
    /// Route class of the cabin layout preset; omitted means the type's suggested one.
    #[serde(default)]
    pub layout_route_class: Option<RouteClass>,
    /// Retrofits every aircraft of the entry already has. May be omitted.
    #[serde(default)]
    pub retrofits: Vec<ScenarioRetrofit>,
}

impl ScenarioFleetEntry {
    /// The entry's retrofits as the simulation stores them.
    pub fn retrofits(&self) -> Retrofits {
        Retrofits {
            efficient_engines: self.retrofits.contains(&ScenarioRetrofit::EfficientEngines),
            long_range_tank: self.retrofits.contains(&ScenarioRetrofit::LongRangeTank),
            wifi: self.retrofits.contains(&ScenarioRetrofit::Wifi),
        }
    }
}

/// The cabin layout of a starting fleet entry: its preset, or the type's
/// suggested preset for the parts it leaves out.
pub fn fleet_entry_layout(
    entry: &ScenarioFleetEntry,
    aircraft_type: &AircraftType,
    defaults: &ServiceDefaults,
    rules: &Rules,
) -> CabinLayout {
    let suggested = suggested_preset(aircraft_type, defaults, rules);
    let preset = LayoutPreset::new(
        entry.layout_purpose.unwrap_or(suggested.purpose),
        entry.layout_route_class.unwrap_or(suggested.route_class),
    );
    preset_layout(aircraft_type, preset, rules)
}

/// A route of the starting network.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioRoute {
    /// IATA code of the first airport.
    pub origin: String,
    /// IATA codes of the intermediate stops, in outbound order; empty for a nonstop route.
    #[serde(default)]
    pub via: Vec<String>,
    /// IATA code of the last airport.
    pub destination: String,
    /// Code of the aircraft type that flies it, in the configuration of the
    /// first starting fleet entry of that type.
    pub aircraft_type: String,
    /// Round trips per week: all year, or in the winter season if
    /// `summer_weekly_round_trips` is set.
    pub weekly_round_trips: u16,
    /// Round trips per week in the summer season, for a seasonal schedule;
    /// omitted means the same all year.
    #[serde(default)]
    pub summer_weekly_round_trips: Option<u16>,
    /// Fare level of every cabin class in basis points of the suggested
    /// fare; omitted means 10000.
    #[serde(default)]
    pub fare_level_bp: Option<u16>,
    /// Service preset; omitted means the airline's default for the route class.
    #[serde(default)]
    pub service_preset: Option<ServicePresetId>,
}

/// A scripted action and the turn it happens in.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptEntry {
    /// Turn number, counting the first month as turn 1.
    pub turn: u32,
    /// The action.
    pub action: ScriptAction,
}

/// A player action written with codes instead of IDs. Routes are found by
/// their airports (`origin`, `via`, `destination`, in either direction)
/// among the player airline's open routes. An aircraft type stands for its
/// configuration in the starting fleet, or its suggested preset layout.
#[allow(missing_docs)] // Field meanings match the Command variants they become.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ScriptAction {
    /// Becomes [`Command::OpenRoute`].
    OpenRoute {
        origin: String,
        #[serde(default)]
        via: Vec<String>,
        destination: String,
        aircraft_type: String,
        weekly_round_trips: u16,
        #[serde(default)]
        fare_level_bp: Option<u16>,
        #[serde(default)]
        service_preset: Option<ServicePresetId>,
    },
    /// Becomes [`Command::CloseRoute`].
    CloseRoute {
        origin: String,
        #[serde(default)]
        via: Vec<String>,
        destination: String,
    },
    /// Becomes [`Command::SetRouteFleet`] with one configuration: the given
    /// type's, or the route's first one.
    SetFrequency {
        origin: String,
        #[serde(default)]
        via: Vec<String>,
        destination: String,
        #[serde(default)]
        aircraft_type: Option<String>,
        weekly_round_trips: u16,
    },
    /// Becomes [`Command::SetFareLevels`] with the same level for every cabin class.
    SetFareLevel {
        origin: String,
        #[serde(default)]
        via: Vec<String>,
        destination: String,
        fare_level_bp: u16,
    },
    /// Becomes [`Command::SetProtection`].
    SetProtection {
        origin: String,
        #[serde(default)]
        via: Vec<String>,
        destination: String,
        protection_bp: u16,
    },
    /// Becomes [`Command::SetOverbooking`].
    SetOverbooking {
        origin: String,
        #[serde(default)]
        via: Vec<String>,
        destination: String,
        overbooking_bp: u16,
    },
    /// Becomes [`Command::LeaseAircraft`].
    LeaseAircraft {
        aircraft_type: String,
        term_turns: u32,
        #[serde(default)]
        age_years: u32,
    },
    /// Becomes [`Command::BuyAircraft`].
    BuyAircraft {
        aircraft_type: String,
        #[serde(default)]
        age_years: u32,
    },
    /// Becomes [`Command::SetServiceDefault`].
    SetServiceDefault {
        route_class: RouteClass,
        preset: ServicePresetId,
    },
    /// Becomes [`Command::SetRouteService`].
    SetRouteService {
        origin: String,
        #[serde(default)]
        via: Vec<String>,
        destination: String,
        preset: ServicePresetId,
    },
    /// Becomes [`Command::Borrow`].
    Borrow { amount_cents: i64 },
    /// Becomes [`Command::Repay`].
    Repay { amount_cents: i64 },
}

/// Why a scenario could not be loaded or a script action resolved.
#[derive(Debug, Error)]
pub enum ScenarioError {
    /// The file is not valid TOML or does not match the format.
    #[error(transparent)]
    Data(#[from] DataError),
    /// An airport code that is not in `airports.csv`.
    #[error("unknown airport code {0}")]
    UnknownAirport(String),
    /// An aircraft type code that is not in `aircraft_types.csv`.
    #[error("unknown aircraft type code {0}")]
    UnknownAircraftType(String),
    /// A script action names a route the airline does not fly.
    #[error("no open route through {0}")]
    UnknownRoute(String),
    /// A starting route breaks a rule.
    #[error("starting route {stops}: {error}")]
    InvalidRoute {
        /// Airport codes joined by dashes.
        stops: String,
        /// The rule it breaks.
        error: CommandError,
    },
    /// A new game asked for a custom home base or name, but the scenario
    /// does not allow it.
    #[error("this scenario does not allow choosing the home base or the airline name")]
    CustomStartNotAllowed,
    /// A starting hub or property breaks a rule.
    #[error("starting hub or property at {airport}: {error}")]
    InvalidAirportSetup {
        /// Airport code.
        airport: String,
        /// The rule it breaks.
        error: CommandError,
    },
    /// A scenario that allows a custom start has starting hubs or property.
    #[error("a scenario with custom_start must not have starting hubs or property")]
    CustomStartWithAirportSetup,
    /// The chosen home base does not exist or serves no city.
    #[error("airport {0:?} cannot be a home base")]
    InvalidHomeBase(AirportId),
    /// A scenario that allows a custom start has starting routes.
    #[error("a scenario with custom_start must not have starting routes")]
    CustomStartWithRoutes,
}

/// Choices the player makes when starting a new game.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct StartChoices {
    /// Airline name; `None` keeps the scenario's.
    pub airline_name: Option<String>,
    /// Home base; `None` keeps the scenario's.
    pub home_base: Option<AirportId>,
    /// Number of AI airlines, 0..=20; `None` keeps the scenario's. Allowed
    /// in every scenario.
    #[serde(default)]
    pub ai_airlines: Option<u8>,
    /// How often random events happen; `None` keeps the scenario's.
    #[serde(default)]
    pub random_events: Option<crate::events::EventFrequency>,
}

/// The player's airline; AI airlines take the IDs after it.
pub const PLAYER: AirlineId = AirlineId(0);

impl Scenario {
    /// Parses a scenario file.
    ///
    /// # Arguments
    /// * `file` - File name for error messages, e.g. `us_east_hubs.toml`.
    /// * `text` - File contents.
    ///
    /// # Errors
    /// [`DataError::Toml`] when the text does not match the format.
    pub fn from_toml(file: &'static str, text: &str) -> Result<Scenario, DataError> {
        toml::from_str(text).map_err(|source| DataError::Toml { file, source })
    }

    /// Builds the starting world.
    ///
    /// # Arguments
    /// * `data` - Static game data.
    /// * `seed` - Master seed; pass [`Scenario::seed`] for the default.
    ///
    /// # Errors
    /// [`ScenarioError`] for unknown codes or starting routes that break rules
    /// (range, capacity, market).
    pub fn build_world(&self, data: &GameData, seed: u64) -> Result<World, ScenarioError> {
        self.build_world_with(data, seed, &StartChoices::default())
    }

    /// Builds the starting world with the player's choices applied.
    ///
    /// # Arguments
    /// * `data` - Static game data.
    /// * `seed` - Master seed.
    /// * `choices` - Name and home base; both optional.
    ///
    /// # Errors
    /// [`ScenarioError::CustomStartNotAllowed`] if a choice is made but the
    /// scenario does not allow it, [`ScenarioError::InvalidHomeBase`] for an
    /// airport that is unknown or serves no city, and the errors of
    /// [`Scenario::build_world`].
    pub fn build_world_with(&self, data: &GameData, seed: u64, choices: &StartChoices) -> Result<World, ScenarioError> {
        let rules = &data.rules;
        if self.custom_start && !self.routes.is_empty() {
            return Err(ScenarioError::CustomStartWithRoutes);
        }
        if self.custom_start && !(self.hubs.is_empty() && self.properties.is_empty()) {
            return Err(ScenarioError::CustomStartWithAirportSetup);
        }
        let is_custom = choices.airline_name.is_some() || choices.home_base.is_some();
        if is_custom && !self.custom_start {
            return Err(ScenarioError::CustomStartNotAllowed);
        }
        let home_base = match choices.home_base {
            Some(id) if id.index() < data.airports.len() && data.airport_city[id.index()].is_some() => id,
            Some(id) => return Err(ScenarioError::InvalidHomeBase(id)),
            None => airport(data, &self.airline.home_base)?,
        };
        let name = choices
            .airline_name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or(&self.airline.name)
            .to_string();
        let defaults = self.airline.service_defaults;
        // Until routes fly, the score is the continental default's.
        let score = rules.service.builtin_effect(defaults.continental).score;
        let mut world = World {
            seed,
            date: GameDate::START,
            settings: WorldSettings {
                volatility: self.volatility,
                bankruptcy_enabled: self.bankruptcy_enabled,
                demand_growth_per_year: rules.demand.growth_per_year,
                random_events: choices.random_events.unwrap_or(self.random_events),
            },
            economy: EconomyState::default(),
            events: Vec::new(),
            airlines: vec![Airline {
                id: PLAYER,
                name,
                home_base,
                is_player: true,
                cash_cents: self.airline.cash_cents,
                debt_cents: self.airline.debt_cents,
                service_defaults: defaults,
                turnaround_buffer_minutes: self.airline.turnaround_buffer_minutes,
                service_penalty: 0,
                service_score: score,
                brand_score: score,
                service_history: vec![score],
                negative_cash_turns: 0,
                bankrupt: false,
                ai_profile: None,
                sale: None,
                dissolved: false,
                hubs: Vec::new(),
                hub_schedules: Vec::new(),
                service_presets: Vec::new(),
                vps: Vec::new(),
                properties: Vec::new(),
                naming_rights: Vec::new(),
                awareness: Vec::new(),
            }],
            aircraft: Vec::new(),
            routes: Vec::new(),
            slots: SlotState::default(),
            used_aircraft_taken: Vec::new(),
        };
        for entry in &self.fleet {
            let type_id = aircraft_type(data, &entry.aircraft_type)?;
            let t = data.aircraft_type(type_id);
            let cabin = fleet_entry_layout(entry, t, &defaults, rules);
            let ownership = match entry.ownership {
                ScenarioOwnership::Owned => Ownership::Owned {
                    book_value_cents: book_value_at_age_cents(t, entry.age_months, rules),
                },
                ScenarioOwnership::DryLease => Ownership::DryLease {
                    rent_cents_per_month: lease_rent_at_age_cents(t, entry.age_months, rules),
                    lease_end_turn: entry.lease_turns_remaining.max(1) - 1,
                },
            };
            for index in 0..entry.count {
                let id = AircraftId(world.aircraft.len() as u32);
                // Aircraft of one entry share an age; spreading them over the
                // check intervals keeps them from all going into the hangar
                // in the same month.
                let (next_c_check_turn, next_d_check_turn) = initial_check_turns(
                    entry.age_months,
                    (index, entry.count),
                    world.date.turn_index(),
                    &rules.maintenance,
                );
                world.aircraft.push(Aircraft {
                    id,
                    airline: PLAYER,
                    aircraft_type: type_id,
                    ownership,
                    age_months: entry.age_months,
                    status: AircraftStatus::Active,
                    rotation_mode: RotationMode::Auto,
                    rotation: Vec::new(),
                    cabin,
                    retrofits: entry.retrofits(),
                    next_c_check_turn,
                    next_d_check_turn,
                });
            }
        }
        // Hubs first: their schedules decide how many aircraft the routes need.
        self.name_hubs(&mut world, data)?;
        let mut openings = Vec::with_capacity(self.routes.len());
        for route in &self.routes {
            openings.push(Command::OpenRoute {
                airline: PLAYER,
                stops: stop_ids(data, &route.origin, &route.via, &route.destination)?,
                assignments: vec![RouteAssignment {
                    config: self.type_config(&world, data, &route.aircraft_type)?,
                    weekly_round_trips: route.weekly_round_trips,
                    seasonal: route.summer_weekly_round_trips.map(|summer| SeasonalTrips {
                        summer,
                        winter: route.weekly_round_trips,
                    }),
                    fare_factor_bp: None,
                }],
                fare_levels_bp: route.fare_level_bp.map(|bp| [bp; 4]),
                service_preset: route.service_preset,
            });
        }
        // Launch charges are not booked: the network exists before the game starts.
        open_starting_routes(&mut world, data, &openings).map_err(|(index, error)| {
            let route = &self.routes[index];
            ScenarioError::InvalidRoute {
                stops: stop_label(&route.origin, &route.via, &route.destination),
                error,
            }
        })?;
        self.hand_over_properties(&mut world, data)?;
        // The starting network holds the slots it flies.
        slots::grandfather(&mut world, data);
        Ok(world)
    }

    /// Resolves the script actions for one turn into commands.
    ///
    /// # Arguments
    /// * `world` - The world as it is before the turn (routes are looked up here).
    /// * `data` - Static game data.
    ///
    /// # Errors
    /// [`ScenarioError`] for unknown codes or routes. Rule violations are not
    /// errors here: the commands are rejected by the turn and reported there.
    pub fn commands_for_turn(&self, world: &World, data: &GameData) -> Result<Vec<Command>, ScenarioError> {
        let turn_number = world.date.turn_index() + 1;
        let mut commands = Vec::new();
        for entry in self.script.iter().filter(|e| e.turn == turn_number) {
            let route =
                |origin: &str, via: &[String], destination: &str| find_route(world, data, origin, via, destination);
            commands.push(match &entry.action {
                ScriptAction::OpenRoute {
                    origin,
                    via,
                    destination,
                    aircraft_type: t,
                    weekly_round_trips,
                    fare_level_bp,
                    service_preset,
                } => Command::OpenRoute {
                    airline: PLAYER,
                    stops: stop_ids(data, origin, via, destination)?,
                    assignments: vec![RouteAssignment {
                        config: self.type_config(world, data, t)?,
                        weekly_round_trips: *weekly_round_trips,
                        seasonal: None,
                        fare_factor_bp: None,
                    }],
                    fare_levels_bp: fare_level_bp.map(|bp| [bp; 4]),
                    service_preset: *service_preset,
                },
                ScriptAction::CloseRoute {
                    origin,
                    via,
                    destination,
                } => Command::CloseRoute {
                    route: route(origin, via, destination)?,
                },
                ScriptAction::SetFrequency {
                    origin,
                    via,
                    destination,
                    aircraft_type: t,
                    weekly_round_trips,
                } => {
                    let id = route(origin, via, destination)?;
                    let config = match t {
                        Some(code) => self.type_config(world, data, code)?,
                        None => world.routes[id.index()]
                            .assignments
                            .first()
                            .map(|a| a.config)
                            .ok_or_else(|| ScenarioError::UnknownRoute(stop_label(origin, via, destination)))?,
                    };
                    Command::SetRouteFleet {
                        route: id,
                        assignments: vec![RouteAssignment {
                            config,
                            weekly_round_trips: *weekly_round_trips,
                            seasonal: None,
                            fare_factor_bp: None,
                        }],
                    }
                }
                ScriptAction::SetFareLevel {
                    origin,
                    via,
                    destination,
                    fare_level_bp,
                } => Command::SetFareLevels {
                    route: route(origin, via, destination)?,
                    fare_levels_bp: [*fare_level_bp; 4],
                },
                ScriptAction::SetProtection {
                    origin,
                    via,
                    destination,
                    protection_bp,
                } => Command::SetProtection {
                    route: route(origin, via, destination)?,
                    protection_bp: *protection_bp,
                },
                ScriptAction::SetOverbooking {
                    origin,
                    via,
                    destination,
                    overbooking_bp,
                } => Command::SetOverbooking {
                    route: route(origin, via, destination)?,
                    overbooking_bp: *overbooking_bp,
                },
                ScriptAction::LeaseAircraft {
                    aircraft_type: t,
                    term_turns,
                    age_years,
                } => {
                    let config = self.type_config(world, data, t)?;
                    Command::LeaseAircraft {
                        airline: PLAYER,
                        aircraft_type: config.aircraft_type,
                        term_turns: *term_turns,
                        age_years: *age_years,
                        cabin: Some(config.cabin),
                        retrofits: config.retrofits,
                    }
                }
                ScriptAction::BuyAircraft {
                    aircraft_type: t,
                    age_years,
                } => {
                    let config = self.type_config(world, data, t)?;
                    Command::BuyAircraft {
                        airline: PLAYER,
                        aircraft_type: config.aircraft_type,
                        age_years: *age_years,
                        cabin: Some(config.cabin),
                        retrofits: config.retrofits,
                    }
                }
                ScriptAction::SetServiceDefault { route_class, preset } => Command::SetServiceDefault {
                    airline: PLAYER,
                    route_class: *route_class,
                    preset: *preset,
                },
                ScriptAction::SetRouteService {
                    origin,
                    via,
                    destination,
                    preset,
                } => Command::SetRouteService {
                    route: route(origin, via, destination)?,
                    preset: *preset,
                },
                ScriptAction::Borrow { amount_cents } => Command::Borrow {
                    airline: PLAYER,
                    amount_cents: *amount_cents,
                },
                ScriptAction::Repay { amount_cents } => Command::Repay {
                    airline: PLAYER,
                    amount_cents: *amount_cents,
                },
            });
        }
        Ok(commands)
    }

    /// Names the starting hubs and sets their schedules.
    fn name_hubs(&self, world: &mut World, data: &GameData) -> Result<(), ScenarioError> {
        for hub in &self.hubs {
            let id = airport(data, &hub.airport)?;
            if id != world.airlines[PLAYER.index()].home_base {
                let command = Command::SetHub {
                    airline: PLAYER,
                    airport: id,
                    is_hub: true,
                };
                apply(world, data, &command).map_err(|error| invalid(&hub.airport, error))?;
            }
            let command = Command::SetHubSchedule {
                airline: PLAYER,
                airport: id,
                schedule: hub.schedule,
            };
            apply(world, data, &command).map_err(|error| invalid(&hub.airport, error))?;
        }
        Ok(())
    }

    /// Hands over the starting property, already open and depreciated for
    /// its age. Nothing is paid: it was built before the game starts.
    fn hand_over_properties(&self, world: &mut World, data: &GameData) -> Result<(), ScenarioError> {
        let turn = world.date.turn_index();
        for entry in &self.properties {
            let id = airport(data, &entry.airport)?;
            if !serves_airport(world, PLAYER, id) {
                return Err(invalid(&entry.airport, CommandError::AirportNotServed(id)));
            }
            for &kind in &entry.kinds {
                let owned = &mut world.airlines[PLAYER.index()].properties;
                if owned.iter().any(|p| p.airport == id && p.kind == kind) {
                    return Err(invalid(&entry.airport, CommandError::PropertyExists(id)));
                }
                let cost = build_cost_cents(kind, data.airport(id), &data.rules);
                let mut property = Property {
                    kind,
                    airport: id,
                    opens_turn: turn,
                    cost_cents: cost,
                    book_value_cents: cost,
                };
                let written_off = monthly_depreciation_cents(&property, &data.rules) * i64::from(entry.age_months);
                property.book_value_cents = (cost - written_off).max(0);
                owned.push(property);
            }
        }
        world.airlines[PLAYER.index()]
            .properties
            .sort_by_key(|p| (p.airport, p.kind));
        Ok(())
    }

    /// The configuration an aircraft type code stands for: the type with the
    /// layout and retrofits of its first starting fleet entry, or its
    /// suggested preset without retrofits.
    fn type_config(&self, world: &World, data: &GameData, code: &str) -> Result<AircraftConfig, ScenarioError> {
        let id = aircraft_type(data, code)?;
        let t = data.aircraft_type(id);
        let defaults = world
            .airlines
            .get(PLAYER.index())
            .map_or(self.airline.service_defaults, |a| a.service_defaults);
        let (cabin, retrofits) = match self.fleet.iter().find(|e| e.aircraft_type == code) {
            Some(entry) => (
                fleet_entry_layout(entry, t, &self.airline.service_defaults, &data.rules),
                entry.retrofits(),
            ),
            None => (
                preset_layout(t, suggested_preset(t, &defaults, &data.rules), &data.rules),
                Retrofits::default(),
            ),
        };
        Ok(AircraftConfig {
            aircraft_type: id,
            cabin,
            retrofits,
        })
    }
}

/// The error of a starting hub or property at an airport.
fn invalid(airport: &str, error: CommandError) -> ScenarioError {
    ScenarioError::InvalidAirportSetup {
        airport: airport.into(),
        error,
    }
}

fn airport(data: &GameData, code: &str) -> Result<AirportId, ScenarioError> {
    data.airport_id(code)
        .ok_or_else(|| ScenarioError::UnknownAirport(code.into()))
}

fn aircraft_type(data: &GameData, code: &str) -> Result<AircraftTypeId, ScenarioError> {
    data.aircraft_type_id(code)
        .ok_or_else(|| ScenarioError::UnknownAircraftType(code.into()))
}

/// The airports of a route written as origin, intermediate stops and destination.
fn stop_ids(data: &GameData, origin: &str, via: &[String], destination: &str) -> Result<Vec<AirportId>, ScenarioError> {
    std::iter::once(origin)
        .chain(via.iter().map(String::as_str))
        .chain(std::iter::once(destination))
        .map(|code| airport(data, code))
        .collect()
}

/// A route's airport codes joined by dashes, for messages.
fn stop_label(origin: &str, via: &[String], destination: &str) -> String {
    std::iter::once(origin)
        .chain(via.iter().map(String::as_str))
        .chain(std::iter::once(destination))
        .collect::<Vec<_>>()
        .join("-")
}

fn find_route(
    world: &World,
    data: &GameData,
    origin: &str,
    via: &[String],
    destination: &str,
) -> Result<RouteId, ScenarioError> {
    let stops = stop_ids(data, origin, via, destination)?;
    world
        .open_routes(PLAYER)
        .find(|r| r.has_stops(&stops))
        .map(|r| r.id)
        .ok_or_else(|| ScenarioError::UnknownRoute(stop_label(origin, via, destination)))
}
