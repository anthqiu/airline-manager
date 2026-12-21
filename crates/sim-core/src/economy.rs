//! Internal economy model (turn pipeline stage 3).
//!
//! The sandbox never reads real-world data. Instead a world business-cycle
//! index, one index per economic region and a fuel-price index are generated
//! each month (program design doc, "Core algorithms", internal economy model):
//!
//! * `x` follows a discrete Ornstein-Uhlenbeck process that reverts to 0.
//! * A shock term `s` models recessions and booms: with a small chance per
//!   month a shock starts, deepens over a few months and then fades.
//! * world index = 1 + x + s + amplitude * sin(2π * turn / period), a slow
//!   sine cycle on top of the noise and the shocks.
//! * region index = 1 + beta * (world index - 1) + r, where `r` is the
//!   region's own OU deviation and `beta` how closely it follows the world.
//! * fuel index = 1 + y, where `y` is another OU process whose noise is
//!   correlated with the business noise.
//!
//! The world's volatility setting scales every noise term, the amplitude and
//! the shock depths; with volatility "none" every index stays at exactly 1.0.
//!
//! [`EconomyState::forecast`] projects the indices ahead with their expected
//! path and an uncertainty band, for the economy outlook screen and for the
//! demand outlook of routes.

use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::ids::RegionId;
use crate::rng::{standard_normal, unit_f64};
use crate::rules::{EconomyRules, RegionRules};

/// Strength of economic swings, a sandbox setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Volatility {
    /// Indices stay at 1.0.
    None,
    /// The default swings.
    #[default]
    Mild,
    /// Twice the default swings.
    Severe,
}

impl Volatility {
    /// Multiplier on noise and cycle amplitude for this setting.
    pub fn scale(self, rules: &EconomyRules) -> f64 {
        match self {
            Volatility::None => rules.volatility_none,
            Volatility::Mild => rules.volatility_mild,
            Volatility::Severe => rules.volatility_severe,
        }
    }
}

/// State of one economic region.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RegionEconomy {
    /// The region's own deviation `r` from the world cycle.
    pub noise: f64,
    /// Business-cycle index of the region this month (1.0 = neutral).
    pub index: f64,
}

impl Default for RegionEconomy {
    fn default() -> Self {
        RegionEconomy { noise: 0.0, index: 1.0 }
    }
}

/// State of the internal economy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EconomyState {
    /// Business-cycle noise term `x`.
    pub business_noise: f64,
    /// Fuel-price noise term `y`.
    pub fuel_noise: f64,
    /// World business-cycle index this month (1.0 = neutral).
    pub business_index: f64,
    /// Fuel price index this month (1.0 = the base price in `rules.toml`).
    pub fuel_index: f64,
    /// Recession (negative) or boom (positive) shock term `s`, in index points.
    #[serde(default)]
    pub shock: f64,
    /// Depth the current shock is building towards, in index points.
    #[serde(default)]
    pub shock_target: f64,
    /// Months the current shock keeps building; 0 once it is fading.
    #[serde(default)]
    pub shock_months_left: u32,
    /// One entry per region of `[[economy.regions]]`, indexed by [`RegionId`].
    /// Empty in saves made before regions existed; filled at the next step.
    #[serde(default)]
    pub regions: Vec<RegionEconomy>,
}

impl Default for EconomyState {
    fn default() -> Self {
        EconomyState {
            business_noise: 0.0,
            fuel_noise: 0.0,
            business_index: 1.0,
            fuel_index: 1.0,
            shock: 0.0,
            shock_target: 0.0,
            shock_months_left: 0,
            regions: Vec::new(),
        }
    }
}

/// One month of a projected index.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ForecastPoint {
    /// Expected value (1.0 = neutral).
    pub expected: f64,
    /// Lower edge of the uncertainty band.
    pub low: f64,
    /// Upper edge of the uncertainty band.
    pub high: f64,
}

/// Projected indices, one point per month ahead (the first point is the next
/// month to be simulated).
#[derive(Debug, Clone, PartialEq)]
pub struct EconomyForecast {
    /// World business-cycle index.
    pub world: Vec<ForecastPoint>,
    /// Fuel price index.
    pub fuel: Vec<ForecastPoint>,
    /// Each region's index, indexed by [`RegionId`].
    pub regions: Vec<Vec<ForecastPoint>>,
}

/// Where the business cycle stands, judged from the index and its expected path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum EconomyPhase {
    /// Above neutral and expected to rise.
    Expansion,
    /// Above neutral but expected to fall.
    Slowdown,
    /// Below neutral and expected to fall further.
    Recession,
    /// Below neutral and expected to rise.
    Recovery,
}

impl EconomyPhase {
    /// Classifies a cycle from the current index and the expected index some
    /// months ahead. An index less than `neutral_band` below 1.0 still
    /// counts as above neutral, so small dips read as a slowdown.
    pub fn classify(current: f64, ahead: f64, neutral_band: f64) -> EconomyPhase {
        match (current >= 1.0 - neutral_band, ahead >= current) {
            (true, true) => EconomyPhase::Expansion,
            (true, false) => EconomyPhase::Slowdown,
            (false, false) => EconomyPhase::Recession,
            (false, true) => EconomyPhase::Recovery,
        }
    }
}

/// Path of the shock term: building towards its target, then fading.
#[derive(Clone, Copy)]
struct Shock {
    value: f64,
    target: f64,
    months_left: u32,
}

impl Shock {
    fn advance(&mut self, recovery: f64) {
        if self.months_left > 0 {
            self.value += (self.target - self.value) / f64::from(self.months_left);
            self.months_left -= 1;
        } else {
            self.value *= 1.0 - recovery;
        }
    }
}

impl EconomyState {
    /// Advances the economy by one month.
    ///
    /// # Arguments
    /// * `turn` - Turn index of the month being simulated (0 = first month).
    /// * `volatility` - The world's volatility setting.
    /// * `rules` - Process parameters.
    /// * `rng` - The environment stage's random stream.
    ///
    /// # Determinism
    /// Always draws two normal deviates, two uniform deviates and one normal
    /// deviate per region, in that order, whatever the state. Uses
    /// `libm::sin` and `libm::sqrt`. Stored values are rounded to 1e-9 so the
    /// saved state stays short and readable.
    pub fn step(&mut self, turn: u32, volatility: Volatility, rules: &EconomyRules, rng: &mut ChaCha8Rng) {
        let z_business = standard_normal(rng);
        let z_independent = standard_normal(rng);
        let u_shock = unit_f64(rng);
        let u_depth = unit_f64(rng);
        let z_regions: Vec<f64> = rules.regions.iter().map(|_| standard_normal(rng)).collect();

        let scale = volatility.scale(rules);
        let rho = rules.fuel_business_correlation;
        let z_fuel = rho * z_business + libm::sqrt(1.0 - rho * rho) * z_independent;

        self.business_noise +=
            -rules.business_reversion * self.business_noise + scale * rules.business_sigma * z_business;
        self.fuel_noise += -rules.fuel_reversion * self.fuel_noise + scale * rules.fuel_sigma * z_fuel;

        // A new shock starts only while none is building.
        if self.shock_months_left == 0 && scale > 0.0 {
            let depth_factor = 0.6 + 0.8 * u_depth;
            let target = if u_shock < rules.recession_chance {
                Some(-rules.recession_depth)
            } else if u_shock < rules.recession_chance + rules.boom_chance {
                Some(rules.boom_depth)
            } else {
                None
            };
            if let Some(depth) = target {
                self.shock_target = round9(self.shock + scale * depth * depth_factor);
                self.shock_months_left = rules.shock_build_months;
            }
        }
        let mut shock = self.shock_path();
        shock.advance(rules.shock_recovery);
        self.shock = round9(shock.value);
        self.shock_months_left = shock.months_left;
        if self.shock_months_left == 0 {
            self.shock_target = 0.0;
        }

        let cycle = cycle_term(turn, scale, rules);
        let clamp = |v: f64| round9(v.clamp(rules.index_floor, rules.index_ceiling));
        self.business_noise = round9(self.business_noise);
        self.fuel_noise = round9(self.fuel_noise);
        self.business_index = clamp(1.0 + self.business_noise + self.shock + cycle);
        self.fuel_index = clamp(1.0 + self.fuel_noise);

        self.regions.resize(rules.regions.len(), RegionEconomy::default());
        for ((region, rule), z) in self.regions.iter_mut().zip(&rules.regions).zip(z_regions) {
            region.noise =
                round9(region.noise - rules.region_reversion * region.noise + scale * rules.region_sigma * z);
            region.index = clamp(regional_index(self.business_index, region.noise, rule));
        }
    }

    /// Business-cycle index of a region this month; the world index for a
    /// region the state does not know yet (a save from before regions).
    pub fn region_index(&self, region: RegionId) -> f64 {
        self.regions
            .get(region.index())
            .map_or(self.business_index, |r| r.index)
    }

    fn shock_path(&self) -> Shock {
        Shock {
            value: self.shock,
            target: self.shock_target,
            months_left: self.shock_months_left,
        }
    }

    /// Projects the indices over the next `rules.forecast_months` months.
    ///
    /// The expected path continues the known parts (mean reversion of the
    /// noise, the sine cycle, a shock already under way); the band widens
    /// with the accumulated noise variance. New shocks are not foreseen.
    ///
    /// # Arguments
    /// * `next_turn` - Turn index of the next month to be simulated.
    /// * `volatility` - The world's volatility setting.
    /// * `rules` - Process parameters.
    ///
    /// # Determinism
    /// Pure arithmetic with `libm`; no RNG.
    pub fn forecast(&self, next_turn: u32, volatility: Volatility, rules: &EconomyRules) -> EconomyForecast {
        let scale = volatility.scale(rules);
        let z = rules.forecast_band_z;
        let clamp = |v: f64| v.clamp(rules.index_floor, rules.index_ceiling);
        let point = |expected: f64, sd: f64| ForecastPoint {
            expected: clamp(expected),
            low: clamp(expected - z * sd),
            high: clamp(expected + z * sd),
        };
        let months = rules.forecast_months;
        let mut world = Vec::with_capacity(months as usize);
        let mut fuel = Vec::with_capacity(months as usize);
        let mut regions: Vec<Vec<ForecastPoint>> = vec![Vec::with_capacity(months as usize); rules.regions.len()];

        let (mut x, mut y) = (self.business_noise, self.fuel_noise);
        let (mut var_x, mut var_y) = (0.0, 0.0);
        let mut region_noise: Vec<f64> = (0..rules.regions.len())
            .map(|i| self.regions.get(i).map_or(0.0, |r| r.noise))
            .collect();
        let mut var_r = 0.0;
        let mut shock = self.shock_path();
        let keep = |reversion: f64| (1.0 - reversion) * (1.0 - reversion);
        for k in 0..months {
            x *= 1.0 - rules.business_reversion;
            y *= 1.0 - rules.fuel_reversion;
            var_x = keep(rules.business_reversion) * var_x + square(scale * rules.business_sigma);
            var_y = keep(rules.fuel_reversion) * var_y + square(scale * rules.fuel_sigma);
            var_r = keep(rules.region_reversion) * var_r + square(scale * rules.region_sigma);
            shock.advance(rules.shock_recovery);
            let expected = clamp(1.0 + x + shock.value + cycle_term(next_turn + k, scale, rules));
            world.push(point(expected, libm::sqrt(var_x)));
            fuel.push(point(1.0 + y, libm::sqrt(var_y)));
            for ((noise, rule), out) in region_noise.iter_mut().zip(&rules.regions).zip(&mut regions) {
                *noise *= 1.0 - rules.region_reversion;
                let sd = libm::sqrt(square(rule.world_beta) * var_x + var_r);
                out.push(point(regional_index(expected, *noise, rule), sd));
            }
        }
        EconomyForecast { world, fuel, regions }
    }
}

/// Long-run growth multiplier of a region relative to the world rate, for an
/// in-game year (1.0 in year 1).
///
/// # Determinism
/// Uses `libm::pow`.
pub fn regional_growth_factor(year: u32, region: &RegionRules) -> f64 {
    libm::pow(1.0 + region.growth_offset_per_year, f64::from(year.saturating_sub(1)))
}

fn regional_index(world_index: f64, noise: f64, rule: &RegionRules) -> f64 {
    1.0 + rule.world_beta * (world_index - 1.0) + noise
}

fn cycle_term(turn: u32, scale: f64, rules: &EconomyRules) -> f64 {
    let phase = 2.0 * core::f64::consts::PI * f64::from(turn) / f64::from(rules.cycle_period_months);
    scale * rules.cycle_amplitude * libm::sin(phase)
}

fn square(v: f64) -> f64 {
    v * v
}

fn round9(v: f64) -> f64 {
    (v * 1e9).round() / 1e9
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::{Stage, stage_rng};
    use crate::rules::Rules;

    const RULES_TOML: &str = include_str!("../../../data/rules.toml");

    fn rules() -> EconomyRules {
        Rules::from_toml(RULES_TOML).unwrap().economy
    }

    #[test]
    fn no_volatility_keeps_indices_at_one() {
        let rules = rules();
        let mut state = EconomyState::default();
        for turn in 0..120 {
            let mut rng = stage_rng(5, 1, 1, Stage::Environment);
            state.step(turn, Volatility::None, &rules, &mut rng);
            assert_eq!(state.business_index, 1.0);
            assert_eq!(state.fuel_index, 1.0);
            assert!(state.regions.iter().all(|r| r.index == 1.0));
        }
        let forecast = state.forecast(120, Volatility::None, &rules);
        assert!(forecast.world.iter().all(|p| p.low == 1.0 && p.high == 1.0));
    }

    #[test]
    fn indices_stay_in_bounds_and_move() {
        let rules = rules();
        let mut state = EconomyState::default();
        let mut moved = false;
        for turn in 0..600 {
            let date = crate::calendar::GameDate::from_turn_index(turn);
            let mut rng = stage_rng(9, date.year, date.month, Stage::Environment);
            state.step(turn, Volatility::Severe, &rules, &mut rng);
            assert!((rules.index_floor..=rules.index_ceiling).contains(&state.business_index));
            assert!((rules.index_floor..=rules.index_ceiling).contains(&state.fuel_index));
            assert_eq!(state.regions.len(), rules.regions.len());
            for r in &state.regions {
                assert!((rules.index_floor..=rules.index_ceiling).contains(&r.index));
            }
            moved |= (state.fuel_index - 1.0).abs() > 0.05;
        }
        assert!(moved);
    }

    #[test]
    fn recessions_happen_over_decades() {
        let rules = rules();
        let mut state = EconomyState::default();
        let mut recessions = 0;
        let mut was_building = false;
        for turn in 0..1200 {
            let date = crate::calendar::GameDate::from_turn_index(turn);
            let mut rng = stage_rng(3, date.year, date.month, Stage::Environment);
            state.step(turn, Volatility::Mild, &rules, &mut rng);
            let building = state.shock_months_left > 0;
            if building && !was_building && state.shock_target < 0.0 {
                recessions += 1;
            }
            was_building = building;
        }
        // About one per decade at the default chance.
        assert!((3..=25).contains(&recessions), "{recessions} recessions in 100 years");
    }

    #[test]
    fn forecast_band_widens_and_contains_the_expected_path() {
        let rules = rules();
        let state = EconomyState {
            business_noise: 0.05,
            ..EconomyState::default()
        };
        let forecast = state.forecast(0, Volatility::Mild, &rules);
        assert_eq!(forecast.world.len(), rules.forecast_months as usize);
        assert_eq!(forecast.regions.len(), rules.regions.len());
        let widths: Vec<f64> = forecast.world.iter().map(|p| p.high - p.low).collect();
        assert!(widths.windows(2).all(|w| w[1] >= w[0]));
        for p in forecast.world.iter().chain(&forecast.fuel) {
            assert!(p.low <= p.expected && p.expected <= p.high);
        }
    }

    #[test]
    fn a_recession_under_way_shows_in_the_forecast() {
        let rules = rules();
        let state = EconomyState {
            shock_target: -0.1,
            shock_months_left: 4,
            ..EconomyState::default()
        };
        let forecast = state.forecast(0, Volatility::None, &rules);
        let lowest = forecast.world.iter().map(|p| p.expected).fold(f64::MAX, f64::min);
        assert!(lowest < 0.92);
    }

    #[test]
    fn phase_follows_level_and_direction() {
        assert_eq!(EconomyPhase::classify(1.02, 1.05, 0.02), EconomyPhase::Expansion);
        assert_eq!(EconomyPhase::classify(1.02, 1.0, 0.02), EconomyPhase::Slowdown);
        assert_eq!(EconomyPhase::classify(0.99, 0.98, 0.02), EconomyPhase::Slowdown);
        assert_eq!(EconomyPhase::classify(0.97, 0.95, 0.02), EconomyPhase::Recession);
        assert_eq!(EconomyPhase::classify(0.97, 0.99, 0.02), EconomyPhase::Recovery);
    }
}
