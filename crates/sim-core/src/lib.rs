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
//! * [`session::Session`] holds a game between turns: the pending command
//!   queue with undo and redo, the preview the screens read, and history.
//! * [`query`] builds the views of the game screens; [`estimate`] gives
//!   quick before-and-after estimates of a change.
//! * [`view::route_network`] builds the map geometry the UI draws.

#![warn(missing_docs)]

pub mod aircraft_type;
pub mod airport;
pub mod booking;
pub mod cabin;
pub mod calendar;
pub mod city;
pub mod command;
pub mod connections;
pub mod demand;
pub mod economics;
pub mod economy;
pub mod error;
pub mod estimate;
pub mod events;
pub mod finance;
pub mod game_data;
pub mod geo;
pub mod hash;
pub mod hub_schedule;
pub mod ids;
pub mod importance;
pub mod intel;
pub mod maintenance;
pub mod manual;
pub mod market;
pub mod operations;
pub mod outlook;
pub mod property;
pub mod query;
pub mod relink;
pub mod report;
pub mod revenue;
pub mod rng;
pub mod rules;
pub mod scenario;
pub mod schedule;
pub mod seasonality;
pub mod service;
pub mod session;
pub mod slots;
pub mod traffic;
pub mod turn;
pub mod used_market;
pub mod view;
pub mod vp;
pub mod world;

pub use error::DataError;
