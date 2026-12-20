//! Internal economy model (turn pipeline stage 3).
//!
//! The sandbox never reads real-world data. Instead a business-cycle index and
//! a fuel-price index are generated each month (program design doc, "Core
//! algorithms", internal economy model):
//!
//! * `x` follows a discrete Ornstein-Uhlenbeck process that reverts to 0.
//! * business index = 1 + x + amplitude * sin(2π * turn / period), a slow sine
//!   cycle on top of the noise.
//! * fuel index = 1 + y, where `y` is another OU process whose noise is
//!   correlated with the business noise.
//!
//! The world's volatility setting scales every noise term and the amplitude;
//! with volatility "none" both indices stay at exactly 1.0.

use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::rng::standard_normal;
use crate::rules::EconomyRules;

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

/// State of the internal economy.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EconomyState {
    /// Business-cycle noise term `x`.
    pub business_noise: f64,
    /// Fuel-price noise term `y`.
    pub fuel_noise: f64,
    /// Business-cycle index this month (1.0 = neutral).
    pub business_index: f64,
    /// Fuel price index this month (1.0 = the base price in `rules.toml`).
    pub fuel_index: f64,
}

impl Default for EconomyState {
    fn default() -> Self {
        EconomyState {
            business_noise: 0.0,
            fuel_noise: 0.0,
            business_index: 1.0,
            fuel_index: 1.0,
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
    /// Always draws exactly two normal deviates. Uses `libm::sin` and
    /// `libm::sqrt`. Indices are rounded to 1e-9 so that tiny platform
    /// differences in intermediate values cannot accumulate (there are none
    /// with `libm`, but the stored state stays short and readable).
    pub fn step(&mut self, turn: u32, volatility: Volatility, rules: &EconomyRules, rng: &mut ChaCha8Rng) {
        let z_business = standard_normal(rng);
        let z_independent = standard_normal(rng);
        let scale = volatility.scale(rules);
        let rho = rules.fuel_business_correlation;
        let z_fuel = rho * z_business + libm::sqrt(1.0 - rho * rho) * z_independent;

        self.business_noise +=
            -rules.business_reversion * self.business_noise + scale * rules.business_sigma * z_business;
        self.fuel_noise += -rules.fuel_reversion * self.fuel_noise + scale * rules.fuel_sigma * z_fuel;
        let phase = 2.0 * core::f64::consts::PI * f64::from(turn) / f64::from(rules.cycle_period_months);
        let cycle = scale * rules.cycle_amplitude * libm::sin(phase);
        let clamp = |v: f64| round9(v.clamp(rules.index_floor, rules.index_ceiling));
        self.business_noise = round9(self.business_noise);
        self.fuel_noise = round9(self.fuel_noise);
        self.business_index = clamp(1.0 + self.business_noise + cycle);
        self.fuel_index = clamp(1.0 + self.fuel_noise);
    }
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

    #[test]
    fn no_volatility_keeps_indices_at_one() {
        let rules = Rules::from_toml(RULES_TOML).unwrap().economy;
        let mut state = EconomyState::default();
        for turn in 0..120 {
            let mut rng = stage_rng(5, 1, 1, Stage::Environment);
            state.step(turn, Volatility::None, &rules, &mut rng);
            assert_eq!(state.business_index, 1.0);
            assert_eq!(state.fuel_index, 1.0);
        }
    }

    #[test]
    fn indices_stay_in_bounds_and_move() {
        let rules = Rules::from_toml(RULES_TOML).unwrap().economy;
        let mut state = EconomyState::default();
        let mut moved = false;
        for turn in 0..600 {
            let date = crate::calendar::GameDate::from_turn_index(turn);
            let mut rng = stage_rng(9, date.year, date.month, Stage::Environment);
            state.step(turn, Volatility::Severe, &rules, &mut rng);
            assert!((rules.index_floor..=rules.index_ceiling).contains(&state.business_index));
            assert!((rules.index_floor..=rules.index_ceiling).contains(&state.fuel_index));
            moved |= (state.fuel_index - 1.0).abs() > 0.05;
        }
        assert!(moved);
    }
}
