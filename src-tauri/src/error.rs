//! The error type every command returns to the UI.

use serde::Serialize;
use sim_core::session::SessionError;
use thiserror::Error;
use ts_rs::TS;

/// Why a command failed, in a form the UI can translate.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, TS)]
#[ts(export)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum AppError {
    /// The embedded base data or a scenario is invalid (a build problem).
    #[error("invalid game data: {0}")]
    Data(String),
    /// No game is in progress.
    #[error("no game is in progress")]
    NoGame,
    /// The session refused the request.
    #[error(transparent)]
    Session(SessionError),
    /// An unknown scenario key.
    #[error("unknown scenario {0}")]
    UnknownScenario(String),
    /// The scenario could not build a world with the given choices.
    #[error("cannot start the scenario: {0}")]
    Scenario(String),
    /// An airport, route or aircraft that does not exist (or is not the player's).
    #[error("not found")]
    NotFound,
    /// A save name with no usable characters.
    #[error("invalid save name")]
    InvalidSaveName,
    /// Reading or writing a save failed.
    #[error("save error: {0}")]
    Save(String),
    /// A request argument is out of range.
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
}

impl From<SessionError> for AppError {
    fn from(error: SessionError) -> AppError {
        AppError::Session(error)
    }
}

impl From<sim_save::SaveError> for AppError {
    fn from(error: sim_save::SaveError) -> AppError {
        AppError::Save(error.to_string())
    }
}

impl From<tauri::Error> for AppError {
    fn from(error: tauri::Error) -> AppError {
        AppError::Save(error.to_string())
    }
}
