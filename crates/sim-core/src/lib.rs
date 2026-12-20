//! Deterministic simulation core of Airline Manager.
//!
//! This crate holds the world state, the data types shared with the UI and the
//! monthly turn pipeline. It is pure: it does no file, network or clock IO, so
//! the same inputs always give bit-identical results on every platform. Callers
//! (the Tauri shell, `sim-cli`) read data files and pass their contents in as
//! strings.
//!
//! At milestone M0 the crate only contains what the technical prototype needs:
//! airport data loading, great-circle geometry, a seeded demo route network and
//! a placeholder monthly turn used for cross-platform determinism hashes.

#![warn(missing_docs)]

pub mod airport;
pub mod error;
pub mod geo;
pub mod ids;
pub mod prototype;
pub mod rng;
pub mod view;

pub use error::DataError;
