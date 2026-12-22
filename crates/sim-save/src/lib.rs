//! Save files of Airline Manager.
//!
//! A save is one `.airsave` file, which is an SQLite database (program design
//! doc, "Saves"). Its tables:
//!
//! | Table | Contents |
//! | --- | --- |
//! | `meta` | Key-value pairs: format version, app version, scenario, airline name, date, seed, save time, state hash. |
//! | `snapshot` | The current [`World`], zstd-compressed JSON (one row). |
//! | `turn_report` | One zstd-compressed JSON [`TurnReport`] per month played. |
//! | `pending_command` | Commands queued for the current turn, as JSON. |
//! | `city` | Code of every city of the base data, by the city ID the save uses. |
//!
//! JSON is used instead of a binary encoding because the world uses
//! internally tagged enums, which binary serde formats cannot read back.
//! Floats are written by `ryu` and read with `serde_json`'s
//! `float_roundtrip`, so a loaded world hashes exactly like the saved one;
//! [`read_save`] checks that.
//!
//! Writes go to a temporary file next to the target, which then replaces
//! the target, so a crash or power cut never leaves a half-written save.
//!
//! This crate does file IO and so is kept out of `sim-core`.

#![warn(missing_docs)]

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::Serialize;
use sim_core::calendar::GameDate;
use sim_core::command::Command;
use sim_core::hash::StateHash;
use sim_core::report::TurnReport;
use sim_core::world::World;
use thiserror::Error;

/// Version of the save format this build writes. Increase it whenever the
/// tables or the encoding of a stored type change, and add a step to
/// `migrate`.
pub const FORMAT_VERSION: u32 = 10;

/// Codes of the cities in saves up to version 9, one per line in ID order.
/// They were all written with the same city list. Each line is the code the
/// city has now, or the code of its airport if it is no longer a city:
/// several codes moved to another city in version 10.
const CITY_CODES_V9: &str = include_str!("city_codes_v9.txt");

/// Oldest save format version this build reads. Version 2 changed the
/// stored world (cabin configurations, multi-stop routes, fare levels) in
/// ways that cannot be filled in from version 1, so version 1 saves are
/// refused with [`SaveError::TooOld`]. Version 3 gave every route one fare
/// level per cabin class; `migrate` upgrades version 2. Version 4 added
/// C and D check turns to aircraft and a turnaround buffer to airlines; both
/// have serde defaults (checks unscheduled until
/// `sim_core::session::Session::restore` schedules them, buffer 0), so
/// version 3 needs no change. Version 5 added AI airlines (profile, sale
/// listing, dissolved flag); the
/// airline fields default to a player-style airline, so version 4 needs no
/// change either. Version 6 added airport slots to the world; they default
/// to off, and `Session::restore` hands out the slots the schedule flies.
/// Version 7 added named hubs to airlines and connections to reports, both
/// defaulting to empty. Version 8 stores service presets as numeric IDs and
/// adds the airline's own presets (default empty);
/// `sim_core::ids::ServicePresetId` still reads the old preset names.
/// Version 9 adds the airline's VPs and their actions in reports (default empty).
/// Version 10 adds the `city` table; older saves use `CITY_CODES_V9`.
pub const OLDEST_READABLE_VERSION: u32 = 2;

/// zstd compression level: a fast level, saves are small.
const ZSTD_LEVEL: i32 = 3;

/// What a save file holds besides the game itself; cheap to read for the
/// save list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveMeta {
    /// Save format version the file was written with.
    pub format_version: u32,
    /// Version of the app that wrote the file.
    pub app_version: String,
    /// Key of the scenario the game started from, e.g. `sandbox_start`.
    pub scenario: String,
    /// The player airline's name.
    pub airline_name: String,
    /// The month the next turn simulates.
    pub date: GameDate,
    /// Master seed of the game.
    pub seed: u64,
    /// When the file was written. Unit: seconds since the Unix epoch.
    pub saved_at_unix_seconds: i64,
    /// [`World::state_hash`] of the stored world, 64 hexadecimal digits.
    pub state_hash: String,
}

/// Everything needed to continue a game.
#[derive(Debug, Clone, PartialEq)]
pub struct SaveGame {
    /// Descriptive data.
    pub meta: SaveMeta,
    /// The committed world at the start of the current turn.
    pub world: World,
    /// Reports of every month played, oldest first.
    pub reports: Vec<TurnReport>,
    /// Commands queued for the current turn.
    pub pending: Vec<Command>,
    /// Code of every city of the base data, indexed by the city IDs used in
    /// the other fields. `sim_core::session::Session::restore` needs it to
    /// load the game with a different city list.
    pub city_codes: Vec<String>,
}

/// Why a save could not be written or read.
#[derive(Debug, Error)]
pub enum SaveError {
    /// The database could not be opened, read or written.
    #[error("save database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// The file system refused an operation.
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    /// Stored data could not be encoded or decoded.
    #[error("save data error: {0}")]
    Json(#[from] serde_json::Error),
    /// The file was written by a newer version of the game.
    #[error("the save uses format version {found}, but this build reads up to {supported}")]
    TooNew {
        /// Version in the file.
        found: u32,
        /// Newest version this build reads.
        supported: u32,
    },
    /// The file was written by an older version of the game whose format
    /// this build no longer reads.
    #[error("the save uses format version {found}, but this build reads from version {oldest}")]
    TooOld {
        /// Version in the file.
        found: u32,
        /// Oldest version this build reads.
        oldest: u32,
    },
    /// The file is not a save or is damaged.
    #[error("the save is damaged: {0}")]
    Corrupt(String),
}

/// Writes a save file, replacing any file at `path`.
///
/// The data goes to `<path>.tmp` first, which then replaces `path`.
///
/// # Errors
/// [`SaveError`] if encoding or any file operation fails; `path` is then
/// left as it was.
pub fn write_save(path: &Path, save: &SaveGame) -> Result<(), SaveError> {
    let temp = temp_path(path);
    if temp.exists() {
        std::fs::remove_file(&temp)?;
    }
    let result = write_database(&temp, save);
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(error);
    }
    std::fs::rename(&temp, path)?;
    Ok(())
}

fn temp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".tmp");
    path.with_file_name(name)
}

fn compress<T: Serialize>(value: &T) -> Result<Vec<u8>, SaveError> {
    let json = serde_json::to_vec(value)?;
    Ok(zstd::encode_all(json.as_slice(), ZSTD_LEVEL)?)
}

fn decompress<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, SaveError> {
    let json = zstd::decode_all(bytes)?;
    Ok(serde_json::from_slice(&json)?)
}

fn write_database(path: &Path, save: &SaveGame) -> Result<(), SaveError> {
    let mut conn = Connection::open(path)?;
    let tx = conn.transaction()?;
    tx.execute_batch(
        "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE snapshot (id INTEGER PRIMARY KEY CHECK (id = 1), world BLOB NOT NULL);
         CREATE TABLE turn_report (
             turn INTEGER PRIMARY KEY,
             year INTEGER NOT NULL,
             month INTEGER NOT NULL,
             report BLOB NOT NULL
         );
         CREATE TABLE pending_command (seq INTEGER PRIMARY KEY, command TEXT NOT NULL);
         CREATE TABLE city (id INTEGER PRIMARY KEY, code TEXT NOT NULL);",
    )?;
    let meta = &save.meta;
    let pairs: [(&str, String); 9] = [
        ("format_version", FORMAT_VERSION.to_string()),
        ("app_version", meta.app_version.clone()),
        ("scenario", meta.scenario.clone()),
        ("airline_name", meta.airline_name.clone()),
        ("year", save.world.date.year.to_string()),
        ("month", save.world.date.month.to_string()),
        ("seed", save.world.seed.to_string()),
        ("saved_at_unix_seconds", meta.saved_at_unix_seconds.to_string()),
        ("state_hash", save.world.state_hash().to_hex()),
    ];
    for (key, value) in pairs {
        tx.execute("INSERT INTO meta (key, value) VALUES (?1, ?2)", params![key, value])?;
    }
    tx.execute(
        "INSERT INTO snapshot (id, world) VALUES (1, ?1)",
        params![compress(&save.world)?],
    )?;
    for report in &save.reports {
        tx.execute(
            "INSERT INTO turn_report (turn, year, month, report) VALUES (?1, ?2, ?3, ?4)",
            params![
                report.date.turn_index(),
                report.date.year,
                report.date.month,
                compress(report)?
            ],
        )?;
    }
    for (seq, command) in save.pending.iter().enumerate() {
        tx.execute(
            "INSERT INTO pending_command (seq, command) VALUES (?1, ?2)",
            params![seq as i64, serde_json::to_string(command)?],
        )?;
    }
    {
        let mut statement = tx.prepare("INSERT INTO city (id, code) VALUES (?1, ?2)")?;
        for (id, code) in save.city_codes.iter().enumerate() {
            statement.execute(params![id as i64, code])?;
        }
    }
    tx.commit()?;
    conn.close().map_err(|(_, e)| e)?;
    Ok(())
}

fn open_read_only(path: &Path) -> Result<Connection, SaveError> {
    Ok(Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?)
}

fn meta_value(conn: &Connection, key: &str) -> Result<String, SaveError> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |row| row.get(0))
        .optional()?
        .ok_or_else(|| SaveError::Corrupt(format!("missing meta key {key}")))
}

fn parse_meta<T: std::str::FromStr>(conn: &Connection, key: &str) -> Result<T, SaveError> {
    meta_value(conn, key)?
        .parse()
        .map_err(|_| SaveError::Corrupt(format!("bad meta value for {key}")))
}

fn read_meta_from(conn: &Connection) -> Result<SaveMeta, SaveError> {
    let format_version: u32 = parse_meta(conn, "format_version")?;
    if format_version > FORMAT_VERSION {
        return Err(SaveError::TooNew {
            found: format_version,
            supported: FORMAT_VERSION,
        });
    }
    Ok(SaveMeta {
        format_version,
        app_version: meta_value(conn, "app_version")?,
        scenario: meta_value(conn, "scenario")?,
        airline_name: meta_value(conn, "airline_name")?,
        date: GameDate {
            year: parse_meta(conn, "year")?,
            month: parse_meta(conn, "month")?,
        },
        seed: parse_meta(conn, "seed")?,
        saved_at_unix_seconds: parse_meta(conn, "saved_at_unix_seconds")?,
        state_hash: meta_value(conn, "state_hash")?,
    })
}

/// Reads only the descriptive data of a save, for the load screen.
///
/// # Errors
/// [`SaveError`] if the file is not a readable save.
pub fn read_meta(path: &Path) -> Result<SaveMeta, SaveError> {
    read_meta_from(&open_read_only(path)?)
}

/// Upgrades the stored world and queued commands of an older format
/// version, as JSON, to the current format, one version at a time.
///
/// # Errors
/// [`SaveError::Corrupt`] for a version this build has no upgrade from.
fn migrate(
    format_version: u32,
    world: &mut serde_json::Value,
    pending: &mut [serde_json::Value],
) -> Result<(), SaveError> {
    let mut version = format_version;
    while version < FORMAT_VERSION {
        match version {
            2 => upgrade_v2(world, pending),
            // Versions 4 to 10 need no change to the world; see OLDEST_READABLE_VERSION.
            3..=9 => {}
            other => return Err(SaveError::Corrupt(format!("unknown format version {other}"))),
        }
        version += 1;
    }
    if version == FORMAT_VERSION {
        Ok(())
    } else {
        Err(SaveError::Corrupt(format!("unknown format version {format_version}")))
    }
}

/// Version 2 to 3: a route's single `fare_level_bp` becomes
/// `fare_levels_bp`, the same level for each of the four cabin classes, in
/// the world and in queued `open_route` and `set_fare_level` commands.
fn upgrade_v2(world: &mut serde_json::Value, pending: &mut [serde_json::Value]) {
    use serde_json::Value;
    /// Replaces `fare_level_bp` in an object by four copies under `fare_levels_bp`.
    fn spread_level(object: &mut serde_json::Map<String, Value>) {
        if let Some(level) = object.remove("fare_level_bp") {
            let levels = match level {
                Value::Null => Value::Null,
                level => Value::Array(vec![level.clone(), level.clone(), level.clone(), level]),
            };
            object.insert("fare_levels_bp".into(), levels);
        }
    }
    if let Some(routes) = world.get_mut("routes").and_then(Value::as_array_mut) {
        for route in routes.iter_mut().filter_map(Value::as_object_mut) {
            spread_level(route);
        }
    }
    for command in pending.iter_mut().filter_map(Value::as_object_mut) {
        if command.get("type").and_then(Value::as_str) == Some("set_fare_level") {
            command.insert("type".into(), Value::String("set_fare_levels".into()));
        }
        spread_level(command);
    }
}

/// Reads a whole save file.
///
/// # Errors
/// [`SaveError::TooNew`] for a save from a newer build,
/// [`SaveError::TooOld`] for a save in a format this build no longer reads,
/// [`SaveError::Corrupt`] if the stored world does not match its recorded
/// state hash or a table is missing, and other [`SaveError`]s for IO and
/// decoding failures.
pub fn read_save(path: &Path) -> Result<SaveGame, SaveError> {
    let conn = open_read_only(path)?;
    let meta = read_meta_from(&conn)?;
    if meta.format_version < OLDEST_READABLE_VERSION {
        return Err(SaveError::TooOld {
            found: meta.format_version,
            oldest: OLDEST_READABLE_VERSION,
        });
    }
    let world_bytes: Vec<u8> = conn.query_row("SELECT world FROM snapshot WHERE id = 1", [], |row| row.get(0))?;
    let world_json = zstd::decode_all(world_bytes.as_slice())?;
    // The hash covers the world exactly as it was written, before any upgrade.
    if StateHash::of_world_json(&world_json).to_hex() != meta.state_hash {
        return Err(SaveError::Corrupt("the world does not match its state hash".into()));
    }
    let mut world: serde_json::Value = serde_json::from_slice(&world_json)?;
    let mut reports = Vec::new();
    let mut statement = conn.prepare("SELECT report FROM turn_report ORDER BY turn")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let bytes: Vec<u8> = row.get(0)?;
        reports.push(decompress(&bytes)?);
    }
    let mut pending = Vec::new();
    let mut statement = conn.prepare("SELECT command FROM pending_command ORDER BY seq")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let text: String = row.get(0)?;
        pending.push(serde_json::from_str::<serde_json::Value>(&text)?);
    }
    let city_codes = if meta.format_version < 10 {
        CITY_CODES_V9.lines().map(str::to_string).collect()
    } else {
        let mut statement = conn.prepare("SELECT code FROM city ORDER BY id")?;
        let codes = statement.query_map([], |row| row.get(0))?;
        codes.collect::<Result<Vec<String>, _>>()?
    };
    migrate(meta.format_version, &mut world, &mut pending)?;
    let world: World = serde_json::from_value(world)?;
    let pending = pending
        .into_iter()
        .map(serde_json::from_value)
        .collect::<Result<Vec<Command>, _>>()?;
    let meta = SaveMeta {
        format_version: FORMAT_VERSION,
        state_hash: world.state_hash().to_hex(),
        ..meta
    };
    Ok(SaveGame {
        meta,
        world,
        reports,
        pending,
        city_codes,
    })
}
