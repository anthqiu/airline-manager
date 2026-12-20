//! Deterministic simulation core of Airline Manager.
//!
//! This crate holds the world state, the data types shared with the UI and the
//! monthly turn pipeline. It is pure: it does no file, network or clock IO, so
//! the same inputs always give bit-identical results on every platform. Callers
//! (the Tauri shell, `sim-cli`) embed or read the data files and pass their
//! contents in as strings.
//!
//! Main entry points:
//!
//! * [`game_data::GameData::load`] parses the base data in `data/`.
//! * [`scenario::Scenario::build_world`] creates a [`world::World`].
//! * [`turn::advance_month`] applies [`command::Command`]s and simulates one
//!   month, returning a [`report::TurnReport`].
//!
//! The M0 [`prototype`] module still backs the map demo in the desktop app.

#![warn(missing_docs)]

pub mod aircraft_type;
pub mod airport;
pub mod booking;
pub mod calendar;
pub mod city;
pub mod command;
pub mod demand;
pub mod economy;
pub mod error;
pub mod finance;
pub mod game_data;
pub mod geo;
pub mod hash;
pub mod ids;
pub mod market;
pub mod prototype;
pub mod report;
pub mod rng;
pub mod rules;
pub mod scenario;
pub mod schedule;
pub mod seasonality;
pub mod turn;
pub mod view;
pub mod world;

pub use error::DataError;
