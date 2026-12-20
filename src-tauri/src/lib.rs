//! Tauri 2 shell of Airline Manager.
//!
//! This crate is the bridge between the React UI and the simulation core. It
//! exposes `#[tauri::command]` functions (commands and queries), runs heavy
//! simulation work on blocking worker threads so the UI stays responsive, and
//! owns all IO. It contains no game rules: those live in `sim-core`.
//!
//! Until the game screens arrive in M2, the app shows the offline basemap
//! with the starting scenario's route network and can run the
//! cross-platform determinism check on that scenario.

#![warn(missing_docs)]

mod commands;
mod state;

use state::AppState;

/// Builds and runs the Tauri application.
///
/// # Panics
/// Panics if the Tauri runtime cannot start (for example, no web view is
/// installed). There is nothing useful the app can do in that case.
pub fn run() {
    #[allow(clippy::expect_used)]
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::get_build_info,
            commands::get_route_network,
            commands::run_determinism_check,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start the Tauri application");
}
