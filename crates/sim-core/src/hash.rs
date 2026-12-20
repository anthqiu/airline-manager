//! State fingerprints for determinism checks.

/// A SHA-256 fingerprint of the simulation state.
///
/// `sim-cli` prints one per turn and CI compares them across platforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateHash(pub [u8; 32]);

impl StateHash {
    /// Formats the hash as 64 lowercase hexadecimal digits.
    pub fn to_hex(&self) -> String {
        use std::fmt::Write;
        self.0.iter().fold(String::with_capacity(64), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
    }
}
