//! Shared application state: base data and cached query results.

use std::sync::{Arc, OnceLock};

use sim_core::game_data::{DataSources, GameData};
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::view::{RouteNetwork, route_network};

/// Base game data compiled into the binary (program design doc, "Modules and
/// code structure"): the installed game ships without loose data files.
const BASE_DATA: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../data/airports.csv"),
    cities_csv: include_str!("../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../data/seasonality.csv"),
    rules_toml: include_str!("../../data/rules.toml"),
};

/// The scenario the app opens until the new-game screen exists.
const SCENARIO_FILE: &str = "m1_europe.toml";
const SCENARIO_TOML: &str = include_str!("../../data/scenarios/m1_europe.toml");

/// Parsed base data and the starting scenario.
pub struct BaseData {
    /// Airports, cities, aircraft types and rules.
    pub game: GameData,
    /// The scenario the app opens.
    pub scenario: Scenario,
}

/// State managed by Tauri and shared by all commands.
#[derive(Default)]
pub struct AppState {
    base_data: OnceLock<Result<Arc<BaseData>, String>>,
    route_network: OnceLock<Result<Arc<RouteNetwork>, String>>,
}

impl AppState {
    /// Returns the parsed base data, parsing it on first use.
    ///
    /// # Errors
    /// A readable message if the embedded data files are invalid.
    pub fn base_data(&self) -> Result<Arc<BaseData>, String> {
        self.base_data
            .get_or_init(|| {
                let game = GameData::load(&BASE_DATA).map_err(|e| e.to_string())?;
                let scenario = Scenario::from_toml(SCENARIO_FILE, SCENARIO_TOML).map_err(|e| e.to_string())?;
                Ok(Arc::new(BaseData { game, scenario }))
            })
            .clone()
    }

    /// Returns the player's route network at the start of the scenario,
    /// building it on first use.
    ///
    /// # Errors
    /// A readable message if the base data or the scenario is invalid.
    pub fn route_network(&self) -> Result<Arc<RouteNetwork>, String> {
        self.route_network
            .get_or_init(|| {
                let data = self.base_data()?;
                let world = data
                    .scenario
                    .build_world(&data.game, data.scenario.seed)
                    .map_err(|e| e.to_string())?;
                Ok(Arc::new(route_network(&world, &data.game, PLAYER)))
            })
            .clone()
    }
}
