//! Shared application state: base data, scenarios and the game in progress.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use serde::Serialize;
use sim_ai::{AiConfig, RivalAi};
use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::AirportId;
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::session::Session;
use sim_core::view::{RouteNetwork, route_network};
use ts_rs::TS;

use crate::error::AppError;

/// Base game data compiled into the binary (program design doc, "Modules and
/// code structure"): the installed game ships without loose data files.
const BASE_DATA: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../data/airports.csv"),
    cities_csv: include_str!("../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../data/seasonality.csv"),
    rules_toml: include_str!("../../data/rules.toml"),
};

/// AI airline profiles (`data/ai_profiles.toml`), embedded like the base data.
const AI_PROFILES: &str = include_str!("../../data/ai_profiles.toml");

/// Scenarios offered on the new-game screen: key (file name without
/// extension), file name and contents. The first one is the default.
const SCENARIOS: [(&str, &str, &str); 3] = [
    (
        "sandbox_start",
        "sandbox_start.toml",
        include_str!("../../data/scenarios/sandbox_start.toml"),
    ),
    (
        "us_east_hubs",
        "us_east_hubs.toml",
        include_str!("../../data/scenarios/us_east_hubs.toml"),
    ),
    (
        "us_global_hubs",
        "us_global_hubs.toml",
        include_str!("../../data/scenarios/us_global_hubs.toml"),
    ),
];

/// The scenario the determinism check and the empty-state map use.
pub const REFERENCE_SCENARIO: &str = "us_east_hubs";

/// A scenario as listed on the new-game screen.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioSummary {
    /// Key to pass to `new_game`.
    pub key: String,
    /// Display name.
    pub name: String,
    /// What the scenario is about.
    pub description: String,
    /// Whether the player may choose the home base and airline name.
    pub custom_start: bool,
    /// The default home base.
    pub default_home_base: AirportId,
    /// The default airline name.
    pub default_airline_name: String,
    /// AI airlines the scenario starts with unless the player picks another number.
    pub default_ai_airlines: u8,
    /// Most AI airlines a game can have.
    pub max_ai_airlines: u8,
}

/// Parsed base data and scenarios.
pub struct BaseData {
    /// Airports, cities, aircraft types and rules.
    pub game: GameData,
    /// Scenarios by key, in the order of [`SCENARIOS`].
    pub scenarios: Vec<(String, Scenario)>,
    /// The AI that founds and runs AI airlines.
    pub ai: RivalAi,
}

impl BaseData {
    /// The scenario with this key.
    pub fn scenario(&self, key: &str) -> Option<&Scenario> {
        self.scenarios.iter().find(|(k, _)| k == key).map(|(_, s)| s)
    }
}

/// A game in progress.
pub struct Game {
    /// Key of the scenario the game started from.
    pub scenario: String,
    /// World, pending commands and history.
    pub session: Session,
}

/// State managed by Tauri and shared by all commands.
#[derive(Default)]
pub struct AppState {
    base_data: OnceLock<Result<Arc<BaseData>, String>>,
    reference_network: OnceLock<Result<Arc<RouteNetwork>, String>>,
    /// The game in progress, if any. Shared with worker threads.
    pub game: Arc<Mutex<Option<Game>>>,
}

impl AppState {
    /// Returns the parsed base data, parsing it on first use.
    ///
    /// # Errors
    /// [`AppError::Data`] if the embedded data files are invalid.
    pub fn base_data(&self) -> Result<Arc<BaseData>, AppError> {
        self.base_data
            .get_or_init(|| {
                let game = GameData::load(&BASE_DATA).map_err(|e| e.to_string())?;
                let scenarios = SCENARIOS
                    .iter()
                    .map(|&(key, file, text)| {
                        Scenario::from_toml(file, text)
                            .map(|s| (key.to_string(), s))
                            .map_err(|e| e.to_string())
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let ai = RivalAi::new(AiConfig::from_toml(AI_PROFILES, &game).map_err(|e| e.to_string())?);
                Ok(Arc::new(BaseData { game, scenarios, ai }))
            })
            .clone()
            .map_err(AppError::Data)
    }

    /// Locks the game slot.
    ///
    /// A poisoned lock (a panic while it was held, which would be a bug in
    /// the core) is recovered rather than propagated, so the player can
    /// still save or start a new game.
    pub fn lock_game(&self) -> MutexGuard<'_, Option<Game>> {
        lock(&self.game)
    }

    /// The starting route network of the reference scenario, shown on the
    /// map before a game is started. Built once.
    ///
    /// # Errors
    /// [`AppError::Data`] if the base data or the scenario is invalid.
    pub fn reference_network(&self) -> Result<Arc<RouteNetwork>, AppError> {
        self.reference_network
            .get_or_init(|| {
                let data = self.base_data().map_err(|e| e.to_string())?;
                let scenario = data
                    .scenario(REFERENCE_SCENARIO)
                    .ok_or_else(|| "missing reference scenario".to_string())?;
                let world = scenario
                    .build_world(&data.game, scenario.seed)
                    .map_err(|e| e.to_string())?;
                Ok(Arc::new(route_network(&world, &data.game, PLAYER)))
            })
            .clone()
            .map_err(AppError::Data)
    }
}

/// Locks a game slot, recovering from a poisoned lock (see [`AppState::lock_game`]).
pub fn lock(game: &Mutex<Option<Game>>) -> MutexGuard<'_, Option<Game>> {
    game.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_scenario_starts_a_game() {
        let state = AppState::default();
        let data = state.base_data().ok().filter(|d| d.scenarios.len() == SCENARIOS.len());
        assert!(data.is_some(), "embedded data or scenarios failed to parse");
        let Some(data) = data else { return };
        for (key, scenario) in &data.scenarios {
            assert!(
                data.game.airport_id(&scenario.airline.home_base).is_some(),
                "{key}: unknown home base"
            );
            assert!(
                scenario.build_world(&data.game, 1).is_ok(),
                "{key}: cannot build a world"
            );
        }
        assert!(data.scenario(REFERENCE_SCENARIO).is_some());
        assert!(state.reference_network().is_ok());
    }
}
