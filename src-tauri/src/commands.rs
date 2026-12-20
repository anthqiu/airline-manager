//! Commands and queries exposed to the UI.
//!
//! Every function here is a thin adapter: it fetches state, hands the work to
//! `sim-core` on a blocking worker thread and returns serialisable results.
//! The returned types are mirrored to TypeScript in `ui/src/bindings/`.

use std::time::Instant;

use serde::Serialize;
use sim_core::turn::advance_month;
use sim_core::view::RouteNetwork;
use tauri::State;
use ts_rs::TS;

use crate::state::AppState;

/// Version and platform of the running build, shown in the UI.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct BuildInfo {
    /// App version from `Cargo.toml`.
    pub version: String,
    /// Operating system the binary was built for, e.g. `windows`, `macos`, `linux`.
    pub target_os: String,
    /// CPU architecture the binary was built for, e.g. `x86_64`, `aarch64`.
    pub target_arch: String,
}

/// Result of [`run_determinism_check`].
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct DeterminismReport {
    /// Number of turns simulated.
    pub turns: u32,
    /// In-game year of the last simulated month.
    pub final_year: u32,
    /// In-game month (1-12) of the last simulated month.
    pub final_month: u8,
    /// State hash after the last turn, 64 hexadecimal digits.
    pub final_hash: String,
    /// Wall-clock time the run took, in milliseconds.
    pub elapsed_ms: u32,
}

/// Returns the version and platform of the running build.
#[tauri::command]
pub fn get_build_info() -> BuildInfo {
    BuildInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        target_os: std::env::consts::OS.to_string(),
        target_arch: std::env::consts::ARCH.to_string(),
    }
}

/// Returns the player's route network for the map.
///
/// The network is built once and cached; later calls clone the cached value.
///
/// # Errors
/// A readable message if the base data is invalid.
#[tauri::command]
pub async fn get_route_network(state: State<'_, AppState>) -> Result<RouteNetwork, String> {
    let network = state.route_network()?;
    Ok((*network).clone())
}

/// Runs the starting scenario (with its scripted commands) for `turns`
/// months and returns the final state hash, so players and testers can compare it across machines.
///
/// # Errors
/// A readable message if `turns` is 0 or above 1200, or the base data is invalid.
#[tauri::command]
pub async fn run_determinism_check(turns: u32, state: State<'_, AppState>) -> Result<DeterminismReport, String> {
    if !(1..=1200).contains(&turns) {
        return Err("turns must be between 1 and 1200".into());
    }
    let data = state.base_data()?;
    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let mut world = data
            .scenario
            .build_world(&data.game, data.scenario.seed)
            .map_err(|e| e.to_string())?;
        let mut last_date = world.date;
        for _ in 0..turns {
            let commands = data
                .scenario
                .commands_for_turn(&world, &data.game)
                .map_err(|e| e.to_string())?;
            last_date = advance_month(&mut world, &data.game, &commands).date;
        }
        let elapsed_ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
        Ok(DeterminismReport {
            turns,
            final_year: last_date.year,
            final_month: last_date.month,
            final_hash: world.state_hash().to_hex(),
            elapsed_ms,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}
