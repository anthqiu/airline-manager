//! Determinism regression test for the M0 prototype.
//!
//! Runs the prototype on the real base data for 60 turns and compares the
//! final state hash with a value recorded on x86_64 Linux. CI runs this test
//! on every target platform, so a mismatch on any of them means the
//! simulation is not bit-identical across platforms.
//!
//! If you change `data/prototype.toml`, `data/airports.csv` or the prototype
//! maths on purpose, update `EXPECTED_FINAL_HASH` and say why in the PR.

use sim_core::airport::parse_airports_csv;
use sim_core::prototype::{PrototypeConfig, PrototypeWorld, run_hash_sequence};

const AIRPORTS_CSV: &str = include_str!("../../../data/airports.csv");
const PROTOTYPE_TOML: &str = include_str!("../../../data/prototype.toml");

/// Final state hash after 60 turns on the base data.
const EXPECTED_FINAL_HASH: &str = "3e34f10457f59d98530ce882700137e9631bf052b1730dd8f10939da03f0a516";

#[test]
fn sixty_turns_match_the_recorded_hash() {
    let airports = parse_airports_csv(AIRPORTS_CSV).unwrap();
    let config = PrototypeConfig::from_toml(PROTOTYPE_TOML).unwrap();
    let hashes = run_hash_sequence(&config, &airports, 60).unwrap();
    assert_eq!(hashes.len(), 60);
    let (summary, hash) = hashes.last().unwrap();
    assert_eq!((summary.year, summary.month), (5, 12));
    assert_eq!(hash.to_hex(), EXPECTED_FINAL_HASH);
}

#[test]
fn same_inputs_give_the_same_world() {
    let airports = parse_airports_csv(AIRPORTS_CSV).unwrap();
    let config = PrototypeConfig::from_toml(PROTOTYPE_TOML).unwrap();
    let a = PrototypeWorld::generate(&config, &airports).unwrap();
    let b = PrototypeWorld::generate(&config, &airports).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.routes.len(), config.route_count as usize);
}
