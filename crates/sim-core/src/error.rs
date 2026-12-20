//! Error types returned by the simulation core.

use thiserror::Error;

/// An error found while parsing or validating game data.
///
/// Data errors name the file and, where possible, the row so that modders can
/// find the problem.
#[derive(Debug, Error)]
pub enum DataError {
    /// A CSV file could not be parsed.
    #[error("{file}: {source}")]
    Csv {
        /// Name of the data file, e.g. `airports.csv`.
        file: &'static str,
        /// The underlying CSV error, which carries the line number.
        #[source]
        source: csv::Error,
    },
    /// A TOML file could not be parsed.
    #[error("{file}: {source}")]
    Toml {
        /// Name of the data file, e.g. `rules.toml`.
        file: &'static str,
        /// The underlying TOML error, which carries the position.
        #[source]
        source: toml::de::Error,
    },
    /// A value is outside its documented range.
    #[error("{file}: {field} is out of range: {reason}")]
    OutOfRange {
        /// Name of the data file.
        file: &'static str,
        /// Key or column that holds the bad value.
        field: String,
        /// Human-readable explanation of the valid range.
        reason: String,
    },
}
