//! Shared application state: base data and cached query results.

use std::sync::{Arc, OnceLock};

use sim_core::airport::{Airport, parse_airports_csv};
use sim_core::prototype::{PrototypeConfig, PrototypeWorld};
use sim_core::view::RouteNetwork;

/// Base data embedded in the binary.
///
/// M0 embeds the files so the prototype runs from any folder without setup.
/// Loading data (and mods) from disk arrives with the data loader in M1.
const AIRPORTS_CSV: &str = include_str!("../../data/airports.csv");
const PROTOTYPE_TOML: &str = include_str!("../../data/prototype.toml");

/// Parsed base data.
pub struct BaseData {
    /// All airports, indexed by `AirportId`.
    pub airports: Vec<Airport>,
    /// Prototype settings.
    pub config: PrototypeConfig,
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
                let airports = parse_airports_csv(AIRPORTS_CSV).map_err(|e| e.to_string())?;
                let config = PrototypeConfig::from_toml(PROTOTYPE_TOML).map_err(|e| e.to_string())?;
                Ok(Arc::new(BaseData { airports, config }))
            })
            .clone()
    }

    /// Returns the demo route network, building it on first use.
    ///
    /// # Errors
    /// A readable message if the base data is invalid or the network cannot
    /// be generated.
    pub fn route_network(&self) -> Result<Arc<RouteNetwork>, String> {
        self.route_network
            .get_or_init(|| {
                let data = self.base_data()?;
                let world = PrototypeWorld::generate(&data.config, &data.airports).map_err(|e| e.to_string())?;
                Ok(Arc::new(world.route_network(&data.airports, data.config.arc_step_km)))
            })
            .clone()
    }
}
