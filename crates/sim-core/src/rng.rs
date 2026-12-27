//! Seeded random number streams.
//!
//! Every stage of the turn pipeline draws from its own ChaCha8 stream derived
//! from `save seed + year/month + stage index`, so adding random draws to one
//! stage never changes the numbers another stage sees.
//!
//! # Determinism
//! The derivation hashes the inputs with SHA-256 in little-endian byte order,
//! and the floating-point helpers only use integer arithmetic, exact
//! conversions and `libm`, so streams are identical on every platform.

use rand_chacha::ChaCha8Rng;
use rand_core::{Rng, SeedableRng};
use sha2::{Digest, Sha256};

/// Index of a pipeline stage, used to derive its random stream.
///
/// Values are part of the save format: never renumber an existing stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Stage {
    /// World generation (no year/month; uses year 0, month 0).
    WorldSetup = 0,
    /// AI airline decisions (stage 2).
    AiDecisions = 2,
    /// Events and external environment: the internal economy model (stage 3).
    Environment = 3,
    /// Demand calculation (stage 6 of the turn pipeline).
    Demand = 6,
    /// Share allocation and booking simulation (stage 7).
    Booking = 7,
    /// Delays, technical failures and cancellations (stage 8).
    Operations = 8,
    /// Random events (stage 3), on their own stream so the economy draws
    /// the same numbers whether events are on or off.
    Events = 13,
}

/// Creates the random stream for one stage of one month.
///
/// # Arguments
/// * `seed` - The save's master seed.
/// * `year` - In-game year (starting at 1; 0 for world setup).
/// * `month` - In-game month 1-12 (0 for world setup).
/// * `stage` - The pipeline stage that will draw from the stream.
pub fn stage_rng(seed: u64, year: u32, month: u8, stage: Stage) -> ChaCha8Rng {
    let mut hasher = Sha256::new();
    hasher.update(b"airline-manager/stage-rng/v1");
    hasher.update(seed.to_le_bytes());
    hasher.update(year.to_le_bytes());
    hasher.update([month, stage as u8]);
    let digest = hasher.finalize();
    let mut key = [0u8; 32];
    key.copy_from_slice(&digest);
    ChaCha8Rng::from_seed(key)
}

/// Creates the random stream of one aircraft on the used market
/// ([`crate::used_market`]). It does not depend on the month, so an aircraft
/// looks the same for as long as it is on offer.
///
/// # Arguments
/// * `seed` - The save's master seed.
/// * `type_code` - Code of the aircraft type.
/// * `key` - What tells it from the other aircraft of its type.
pub fn listing_rng(seed: u64, type_code: &str, key: [u32; 3]) -> ChaCha8Rng {
    let mut hasher = Sha256::new();
    hasher.update(b"airline-manager/used-listing-rng/v1");
    hasher.update(seed.to_le_bytes());
    for part in key {
        hasher.update(part.to_le_bytes());
    }
    // Last because it is the only part whose length varies.
    hasher.update(type_code.as_bytes());
    let digest = hasher.finalize();
    let mut bytes = [0u8; 32];
    bytes.copy_from_slice(&digest);
    ChaCha8Rng::from_seed(bytes)
}

/// Draws a uniform `f64` in `[0, 1)` with 53 bits of precision.
pub fn unit_f64(rng: &mut ChaCha8Rng) -> f64 {
    (rng.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

/// Draws a uniform integer in `[0, bound)` without modulo bias.
///
/// Returns 0 when `bound` is 0.
pub fn below(rng: &mut ChaCha8Rng, bound: u64) -> u64 {
    if bound == 0 {
        return 0;
    }
    // Lemire's widening-multiply method with rejection.
    let threshold = bound.wrapping_neg() % bound;
    loop {
        let product = u128::from(rng.next_u64()) * u128::from(bound);
        if (product as u64) >= threshold {
            return (product >> 64) as u64;
        }
    }
}

/// Draws a standard normal deviate with the Box-Muller transform.
///
/// # Determinism
/// Uses `libm::log`, `libm::sqrt` and `libm::cos`.
pub fn standard_normal(rng: &mut ChaCha8Rng) -> f64 {
    // 1 - u is in (0, 1], so the logarithm is finite.
    let u1 = 1.0 - unit_f64(rng);
    let u2 = unit_f64(rng);
    libm::sqrt(-2.0 * libm::log(u1)) * libm::cos(2.0 * core::f64::consts::PI * u2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_differ_by_stage_and_month() {
        let a = stage_rng(1, 1, 1, Stage::Demand).next_u64();
        let b = stage_rng(1, 1, 2, Stage::Demand).next_u64();
        let c = stage_rng(1, 1, 1, Stage::WorldSetup).next_u64();
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_eq!(a, stage_rng(1, 1, 1, Stage::Demand).next_u64());
    }

    #[test]
    fn below_stays_in_range() {
        let mut rng = stage_rng(7, 0, 0, Stage::WorldSetup);
        for _ in 0..1000 {
            assert!(below(&mut rng, 3) < 3);
        }
    }
}
