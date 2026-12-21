//! AI profiles: the tunable behaviour of each kind of AI airline.
//!
//! Parsed from `data/ai_profiles.toml`, which documents every key. A profile
//! decides how an AI airline is founded (hub, fleet, network) and how it
//! reacts every month (fares, frequencies, routes, fleet, debt).

use std::collections::BTreeMap;

use serde::Deserialize;
use sim_core::DataError;
use sim_core::game_data::GameData;
use sim_core::world::ServiceDefaults;

/// File name used in error messages.
const FILE: &str = "ai_profiles.toml";

/// The parsed `ai_profiles.toml`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiConfig {
    /// Word lists for fictional airline names.
    pub names: NameLists,
    /// Profiles by key, in key order.
    pub profiles: BTreeMap<String, AiProfile>,
}

/// Word lists airline names are built from: one word and one suffix.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NameLists {
    /// Name words, such as "Halcyon".
    pub words: Vec<String>,
    /// Suffixes, such as "Airways".
    pub suffixes: Vec<String>,
}

/// One aircraft type of a profile's fleet and its share of the fleet.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleetShare {
    /// Aircraft type code.
    #[serde(rename = "type")]
    pub aircraft_type: String,
    /// Share of the starting fleet, 0..=1.
    pub share: f64,
}

/// How one kind of AI airline is founded and run. See `ai_profiles.toml`
/// for the meaning and unit of each field.
#[allow(missing_docs)] // Documented key by key in ai_profiles.toml.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiProfile {
    pub weight: u32,
    pub hub_rank: [u32; 2],
    pub destination_rank_max: u32,
    pub route_km: [u32; 2],
    pub fleet_size: [u32; 2],
    pub fleet: Vec<FleetShare>,
    pub leased_share: f64,
    pub age_months: [u32; 2],
    pub cash_per_aircraft_cents: i64,
    pub debt_per_aircraft_cents: i64,
    pub service_defaults: ServiceDefaults,
    pub fare_level_bp: u16,
    pub fare_band_bp: [u16; 2],
    pub fare_step_bp: u16,
    pub capture_share: f64,
    pub target_load_factor_bp: u32,
    pub weekly_round_trips: [u16; 2],
    pub raise_fare_above_lf_bp: u32,
    pub cut_fare_below_lf_bp: u32,
    pub add_trip_above_lf_bp: u32,
    pub drop_trip_below_lf_bp: u32,
    pub close_below_margin_bp: i32,
    pub close_after_months: u32,
    pub expand_every_turns: u32,
    pub cash_reserve_months: u32,
    pub grow_above_lf_bp: u32,
    pub lease_term_turns: u32,
    pub hub_waves: u8,
}

fn out_of_range(field: impl Into<String>, reason: &str) -> DataError {
    DataError::OutOfRange {
        file: FILE,
        field: field.into(),
        reason: reason.into(),
    }
}

impl AiConfig {
    /// Parses and validates `ai_profiles.toml`.
    ///
    /// # Arguments
    /// * `text` - File contents.
    /// * `data` - Game data, to check aircraft type codes and fare bands.
    ///
    /// # Errors
    /// [`DataError::Toml`] when the text does not match the format and
    /// [`DataError::OutOfRange`] for a value outside its documented range
    /// or an unknown aircraft type.
    pub fn from_toml(text: &str, data: &GameData) -> Result<AiConfig, DataError> {
        let config: AiConfig = toml::from_str(text).map_err(|source| DataError::Toml { file: FILE, source })?;
        config.validate(data)?;
        Ok(config)
    }

    fn validate(&self, data: &GameData) -> Result<(), DataError> {
        if self.names.words.is_empty() || self.names.suffixes.is_empty() {
            return Err(out_of_range("names", "words and suffixes must not be empty"));
        }
        if self.profiles.values().all(|p| p.weight == 0) {
            return Err(out_of_range("profiles", "at least one profile needs a weight > 0"));
        }
        let (band_min, band_max) = sim_core::command::fare_level_band(data);
        for (key, p) in &self.profiles {
            let field = |name: &str| format!("profiles.{key}.{name}");
            let ordered = |pair: [u32; 2]| pair[0] <= pair[1];
            if !ordered(p.hub_rank) || p.hub_rank[0] == 0 {
                return Err(out_of_range(
                    field("hub_rank"),
                    "must be [min, max] with 1 <= min <= max",
                ));
            }
            if !ordered(p.route_km) || !ordered(p.age_months) {
                return Err(out_of_range(field("route_km/age_months"), "must be [min, max]"));
            }
            if !ordered(p.fleet_size) || p.fleet_size[0] == 0 {
                return Err(out_of_range(field("fleet_size"), "must be [min, max] with min >= 1"));
            }
            if p.fleet.is_empty() || (p.fleet.iter().map(|f| f.share).sum::<f64>() - 1.0).abs() > 1e-6 {
                return Err(out_of_range(field("fleet"), "must list types whose shares sum to 1"));
            }
            if let Some(f) = p
                .fleet
                .iter()
                .find(|f| data.aircraft_type_id(&f.aircraft_type).is_none())
            {
                return Err(out_of_range(
                    field("fleet"),
                    &format!("unknown type {}", f.aircraft_type),
                ));
            }
            if !(0.0..=1.0).contains(&p.leased_share) || !(0.0..=1.0).contains(&p.capture_share) {
                return Err(out_of_range(
                    field("leased_share/capture_share"),
                    "must be within 0..=1",
                ));
            }
            let [low, high] = p.fare_band_bp;
            if low > high || low < band_min || high > band_max || !(low..=high).contains(&p.fare_level_bp) {
                return Err(out_of_range(
                    field("fare_band_bp"),
                    "must lie in the rules' fare band and contain fare_level_bp",
                ));
            }
            let [fewest, most] = p.weekly_round_trips;
            if fewest == 0 || fewest > most {
                return Err(out_of_range(
                    field("weekly_round_trips"),
                    "must be [min, max] with min >= 1",
                ));
            }
            if p.hub_waves > data.rules.hubs.max_waves {
                return Err(out_of_range(field("hub_waves"), "must be at most hubs.max_waves"));
            }
            if p.expand_every_turns == 0 || p.target_load_factor_bp == 0 || p.lease_term_turns == 0 {
                return Err(out_of_range(
                    field("expand_every_turns/target_load_factor_bp/lease_term_turns"),
                    "must be > 0",
                ));
            }
            if p.cash_per_aircraft_cents < 0 || p.debt_per_aircraft_cents < 0 {
                return Err(out_of_range(field("cash/debt"), "must be >= 0"));
            }
        }
        Ok(())
    }

    /// The profile with this key.
    pub fn profile(&self, key: &str) -> Option<&AiProfile> {
        self.profiles.get(key)
    }
}
