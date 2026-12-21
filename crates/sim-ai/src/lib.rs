//! AI airlines for Airline Manager.
//!
//! The program design doc gives AI airlines their own crate so `sim-core`
//! holds only the rules. This crate:
//!
//! * parses the AI profiles (`data/ai_profiles.toml`, [`AiConfig`]);
//! * founds the AI airlines of a new game ([`found_rivals`]);
//! * decides their commands every month ([`RivalAi`], an
//!   [`AirlineAi`](sim_core::turn::AirlineAi) that stage 2 of the turn calls).
//!
//! AI airlines play by the player's rules: every decision is a
//! [`Command`](sim_core::command::Command) the core validates, and they see
//! only the world at the start of the turn and last month's report.
//!
//! # Determinism
//! Founding draws from the world-setup stream and monthly decisions from
//! the stage-2 stream; iteration is in ID or key order and all maths goes
//! through `sim-core`'s `libm`-based functions.

#![warn(missing_docs)]

pub mod founding;
pub mod network;
pub mod planner;
pub mod profile;

pub use founding::{MAX_AI_AIRLINES, found_rivals};
pub use planner::RivalAi;
pub use profile::AiConfig;
