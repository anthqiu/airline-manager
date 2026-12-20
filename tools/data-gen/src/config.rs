//! Generator settings read from `tools/data-gen/config.toml`.
//!
//! Each key is documented with its unit and range in that file.

use std::collections::BTreeMap;

use serde::Deserialize;

/// All generator settings.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub airport_types: Vec<String>,
    pub long_runway_min_ft: u32,
    pub min_population: u64,
    pub merge_radius_km: f64,
    pub airport_radius_km: f64,
    pub airport_distance_floor_km: f64,
    pub income_reference: f64,
    pub income_min: f64,
    pub income_max: f64,
    pub income_default: f64,
    pub business_base: f64,
    pub business_per_decade: f64,
    pub business_capital_bonus: f64,
    pub business_world_city_bonus: f64,
    pub business_megacity_bonus: f64,
    pub business_min: f64,
    pub business_max: f64,
    pub tourism_base: f64,
    pub tourism_per_decade: f64,
    pub tourism_scale: f64,
    pub tourism_capital_bonus: f64,
    pub tourism_min: f64,
    pub tourism_max: f64,
    pub tourism_default: f64,
    pub tourism_latest_year: u32,
    pub tourism_small_city_large_airport_bonus: f64,
    pub tropics_lat_deg: f64,
    pub cold_lat_deg: f64,
    pub warm_tourism_min: f64,
    pub warm_max_lat_deg: f64,
    pub resort_max_population: u64,
    pub resort_tourism_min: f64,
    pub resort_max_lat_deg: f64,
    /// Natural Earth ADM0_A3 to World Bank country code.
    pub country_aliases: BTreeMap<String, String>,
    /// Country data for countries the World Bank does not cover, by World Bank-style code.
    pub country_overrides: BTreeMap<String, CountryOverride>,
    /// `"<Natural Earth NAME>/<ISO country>"` to IATA metropolitan code.
    pub metro_codes: BTreeMap<String, String>,
}

/// Country data supplied by hand (see `[country_overrides]`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountryOverride {
    pub region: String,
    pub gdp_per_capita: f64,
    pub arrivals: f64,
}

impl Config {
    /// Parses the settings file.
    ///
    /// # Errors
    /// A readable message for syntax errors and unknown or missing keys.
    pub fn from_toml(text: &str) -> Result<Config, String> {
        toml::from_str(text).map_err(|e| format!("config.toml: {e}"))
    }
}
