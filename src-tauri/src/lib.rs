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
//!
//! The main window and its native look (window material, title bar) are set
//! up in [`native`].

#![warn(missing_docs)]

mod commands;
mod error;
mod native;
mod saves;
mod state;

use state::AppState;
use tauri::Manager;
use tauri_plugin_window_state::StateFlags;

/// Builds and runs the Tauri application.
///
/// # Panics
/// Panics if the Tauri runtime cannot start (for example, no web view is
/// installed). There is nothing useful the app can do in that case.
pub fn run() {
    #[allow(clippy::expect_used)]
    tauri::Builder::default()
        .plugin(
            // Restore size, position and maximised state, but never show the
            // window early: `native` shows it once the page has loaded.
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::all() & !StateFlags::VISIBLE)
                .build(),
        )
        .manage(AppState::default())
        .setup(|app| {
            let shell = native::create_main_window(app)?;
            app.manage(shell);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_build_info,
            commands::list_scenarios,
            commands::new_game,
            commands::get_route_network,
            commands::get_rival_network,
            commands::get_competitors,
            commands::get_slot_overview,
            commands::get_hub_overview,
            commands::get_service_overview,
            commands::get_vp_overview,
            commands::get_property_overview,
            commands::get_airport_detail,
            commands::get_airport_traffic,
            commands::get_airport_links,
            commands::get_flight_schedule,
            commands::get_route_info,
            commands::get_competitor_detail,
            commands::list_airports,
            commands::get_aircraft_catalog,
            commands::get_used_market,
            commands::get_manual_facts,
            commands::get_overview,
            commands::get_routes,
            commands::get_route_detail,
            commands::get_fleet,
            commands::get_fleet_configs,
            commands::get_cabin_preview,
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
            commands::get_economy_outlook,
            commands::save_game,
            commands::list_saves,
            commands::load_game,
            commands::delete_save,
            native::get_shell_info,
            commands::run_determinism_check,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start the Tauri application");
}
