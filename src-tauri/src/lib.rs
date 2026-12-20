//! Tauri 2 shell of Airline Manager.
//!
//! This crate is the bridge between the React UI and the simulation core. It
//! exposes `#[tauri::command]` functions (commands and queries), runs heavy
//! simulation work on blocking worker threads so the UI stays responsive, and
//! owns all IO. It contains no game rules: those live in `sim-core`.
//!
//! A game in progress is held in [`state::AppState`] as a
//! `sim_core::session::Session`; commands queue player actions, queries read
//! the screens' views, and saves go through `sim-save` into the platform
//! data directory.

#![warn(missing_docs)]

mod commands;
mod error;
mod saves;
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
            commands::list_scenarios,
            commands::new_game,
            commands::get_route_network,
            commands::list_airports,
            commands::get_aircraft_catalog,
            commands::get_overview,
            commands::get_routes,
            commands::get_route_detail,
            commands::get_fleet,
            commands::get_schedule,
            commands::get_market,
            commands::get_pending,
            commands::submit_command,
            commands::undo,
            commands::redo,
            commands::clear_pending,
            commands::estimate,
            commands::end_turn,
            commands::get_report,
            commands::get_history,
            commands::save_game,
            commands::list_saves,
            commands::load_game,
            commands::delete_save,
            commands::run_determinism_check,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start the Tauri application");
}
