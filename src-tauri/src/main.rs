//! Desktop entry point. All logic lives in [`airline_manager_lib`].

// Hide the extra console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    airline_manager_lib::run();
}
