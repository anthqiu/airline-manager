//! State fingerprints for determinism checks.

/// A SHA-256 fingerprint of the simulation state.
///
/// `sim-cli` prints one per turn and CI compares them across platforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateHash(pub [u8; 32]);

impl StateHash {
    /// Fingerprints a world from its `serde_json` encoding, as
    /// [`crate::world::World::state_hash`] does. Lets a save of an older
    /// format, whose world no longer deserialises as is, be checked before
    /// it is upgraded.
    pub fn of_world_json(json: &[u8]) -> Self {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(b"airline-manager/world/v1");
        hasher.update(json);
        StateHash(hasher.finalize().into())
    }

    /// Formats the hash as 64 lowercase hexadecimal digits.
    pub fn to_hex(&self) -> String {
        use std::fmt::Write;
        self.0.iter().fold(String::with_capacity(64), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
    }
}
