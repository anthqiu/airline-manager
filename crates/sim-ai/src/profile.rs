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
    /// How the player's VPs behave.
    pub vp: VpConfig,
    /// When AI airlines and the airport-business VP build airport property
    /// and buy stadium naming rights.
    pub business: BusinessConfig,
}

/// Airport property and naming rights decisions (`[business]` in
/// `ai_profiles.toml`), shared by AI airlines and the airport-business VP.
#[allow(missing_docs)] // Documented key by key in ai_profiles.toml.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BusinessConfig {
    pub lounge_min_premium: u32,
    pub sell_lounge_below_premium: u32,
    pub payback_years: u32,
    pub naming_min_passengers: u32,
    pub naming_max_revenue_bp: u32,
}

/// How the player's VPs behave by skill (`[vp]` in `ai_profiles.toml`).
#[allow(missing_docs)] // Documented key by key in ai_profiles.toml.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VpConfig {
    pub base_profile: String,
    pub fare_band_bp: [u16; 2],
    pub weekly_round_trips: [u16; 2],
    pub destination_rank_max: u32,
    pub route_km: [u32; 2],
    pub review_share_bp: [u32; 5],
    pub slack_bp: [u32; 5],
    pub expand_every_turns: [u32; 5],
    pub expansion_candidates: [usize; 5],
    pub seasonal_split_min: f64,
    pub store_below_outlook: f64,
    pub fast_min_saving: f64,
    pub fast_fare_per_hour: f64,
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
        self.validate_business()?;
        self.validate_vp(data)
    }

    fn validate_business(&self) -> Result<(), DataError> {
        let b = &self.business;
        if b.sell_lounge_below_premium > b.lounge_min_premium
            || !(1..=50).contains(&b.payback_years)
            || b.naming_max_revenue_bp > 10_000
        {
            return Err(out_of_range(
                "business",
                "sell_lounge_below_premium must not exceed lounge_min_premium, payback_years must be within 1..=50 and naming_max_revenue_bp within 0..=10000",
            ));
        }
        Ok(())
    }

    fn validate_vp(&self, data: &GameData) -> Result<(), DataError> {
        let v = &self.vp;
        if self.profile(&v.base_profile).is_none() {
            return Err(out_of_range("vp.base_profile", "must name a profile"));
        }
        let (band_min, band_max) = sim_core::command::fare_level_band(data);
        let [low, high] = v.fare_band_bp;
        if low > high || low < band_min || high > band_max {
            return Err(out_of_range(
                "vp.fare_band_bp",
                "must be [min, max] inside the rules' fare band",
            ));
        }
        if v.weekly_round_trips[0] == 0 || v.weekly_round_trips[0] > v.weekly_round_trips[1] {
            return Err(out_of_range(
                "vp.weekly_round_trips",
                "must be [min, max] with min >= 1",
            ));
        }
        if v.route_km[0] > v.route_km[1] {
            return Err(out_of_range("vp.route_km", "must be [min, max]"));
        }
        if v.review_share_bp.iter().any(|&bp| !(1..=10_000).contains(&bp))
            || v.expand_every_turns.contains(&0)
            || v.expansion_candidates.contains(&0)
        {
            return Err(out_of_range(
                "vp",
                "review_share_bp must be within 1..=10000, expand_every_turns and expansion_candidates > 0",
            ));
        }
        if [
            v.seasonal_split_min,
            v.store_below_outlook,
            v.fast_min_saving,
            v.fast_fare_per_hour,
        ]
        .iter()
        .any(|x| !(0.0..=1.0).contains(x))
        {
            return Err(out_of_range(
                "vp",
                "seasonal_split_min, store_below_outlook, fast_min_saving and fast_fare_per_hour must be within 0..=1",
            ));
        }
        Ok(())
    }

    /// The profile a VP of this skill plans with: the base profile's
    /// thresholds, the `[vp]` overrides and the skill's slack. `None` when
    /// the base profile is missing (validation prevents it).
    pub fn vp_profile(&self, skill: u8) -> Option<AiProfile> {
        let v = &self.vp;
        let level = usize::from(skill.clamp(1, 5) - 1);
        let slack = v.slack_bp[level];
        let mut p = self.profile(&v.base_profile)?.clone();
        p.fare_band_bp = v.fare_band_bp;
        p.fare_level_bp = p.fare_level_bp.clamp(v.fare_band_bp[0], v.fare_band_bp[1]);
        p.weekly_round_trips = v.weekly_round_trips;
        p.destination_rank_max = v.destination_rank_max;
        p.route_km = v.route_km;
        p.raise_fare_above_lf_bp += slack;
        p.add_trip_above_lf_bp += slack;
        p.grow_above_lf_bp += slack;
        p.cut_fare_below_lf_bp = p.cut_fare_below_lf_bp.saturating_sub(slack);
        p.drop_trip_below_lf_bp = p.drop_trip_below_lf_bp.saturating_sub(slack);
        p.expand_every_turns = v.expand_every_turns[level];
        Some(p)
    }

    /// The profile with this key.
    pub fn profile(&self, key: &str) -> Option<&AiProfile> {
        self.profiles.get(key)
    }
}
