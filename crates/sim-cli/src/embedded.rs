//! Base game data compiled into the binary.
//!
//! The installed game ships without loose data files (program design doc,
//! "Modules and code structure"): `include_str!` embeds them at build time
//! and `sim-core` parses the strings.

use sim_core::game_data::DataSources;

/// The embedded base data files.
pub const BASE_DATA: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};

/// The embedded AI profiles (`data/ai_profiles.toml`).
pub const AI_PROFILES: &str = include_str!("../../../data/ai_profiles.toml");

/// Embedded scenarios: file name and contents.
pub const SCENARIOS: &[(&str, &str)] = &[
    (
        "us_east_hubs.toml",
        include_str!("../../../data/scenarios/us_east_hubs.toml"),
    ),
    (
        "us_global_hubs.toml",
        include_str!("../../../data/scenarios/us_global_hubs.toml"),
    ),
    (
        "sandbox_start.toml",
        include_str!("../../../data/scenarios/sandbox_start.toml"),
    ),
];

/// Looks up an embedded scenario by name, with or without the `.toml` suffix.
pub fn scenario(name: &str) -> Option<(&'static str, &'static str)> {
    let wanted = name.strip_suffix(".toml").unwrap_or(name);
    SCENARIOS
        .iter()
        .find(|(file, _)| file.strip_suffix(".toml") == Some(wanted))
        .copied()
}
