//! Save slots on disk: manual saves and the rotating autosaves.
//!
//! Saves live in `<app data dir>/saves/` (Tauri's platform data directory,
//! which is also inside the sandbox container on the Mac App Store build).
//! Manual saves are named by the player; autosaves are written after every
//! turn to `autosave-1.airsave` .. `autosave-3.airsave` in turn, so the last
//! three turns can always be restored.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sim_core::calendar::GameDate;
use sim_save::{FORMAT_VERSION, SaveGame, SaveMeta};
use ts_rs::TS;

use crate::error::AppError;
use crate::state::Game;

/// File extension of save files.
const EXTENSION: &str = "airsave";
/// Number of autosaves kept.
const AUTOSAVE_SLOTS: u32 = 3;
/// Longest save name, in characters.
const MAX_NAME_CHARS: usize = 60;

/// One save file as listed on the load screen.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct SaveSummary {
    /// File name, to pass to `load_game`.
    pub file_name: String,
    /// Whether the game wrote it automatically.
    pub is_autosave: bool,
    /// The player airline's name.
    pub airline_name: String,
    /// Key of the scenario the game started from.
    pub scenario: String,
    /// The month the saved game is at.
    pub date: GameDate,
    /// When it was written. Unit: seconds since the Unix epoch.
    #[ts(type = "number")]
    pub saved_at_unix_seconds: i64,
}

/// Turns a player-typed name into a file name, keeping letters, digits,
/// spaces, `-` and `_`.
///
/// # Errors
/// [`AppError::InvalidSaveName`] if nothing usable is left, or the name
/// would collide with the autosave names.
pub fn file_name_for(name: &str) -> Result<String, AppError> {
    let cleaned: String = name
        .trim()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .take(MAX_NAME_CHARS)
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() || cleaned.to_ascii_lowercase().starts_with("autosave") {
        return Err(AppError::InvalidSaveName);
    }
    Ok(format!("{cleaned}.{EXTENSION}"))
}

/// The autosave file written after the turn with this index.
pub fn autosave_file_name(turn_index: u32) -> String {
    format!("autosave-{}.{EXTENSION}", turn_index % AUTOSAVE_SLOTS + 1)
}

/// Resolves a file name from the save list inside `dir`, refusing anything
/// that is not a plain `.airsave` file name.
///
/// # Errors
/// [`AppError::NotFound`] for names with path separators or another extension.
pub fn path_in(dir: &Path, file_name: &str) -> Result<PathBuf, AppError> {
    let path = Path::new(file_name);
    let is_plain =
        path.file_name().is_some_and(|n| n == path.as_os_str()) && path.extension().is_some_and(|e| e == EXTENSION);
    if !is_plain {
        return Err(AppError::NotFound);
    }
    Ok(dir.join(path))
}

/// Picks a free file name in `dir` for a save imported from `source`: the
/// source's name, cleaned as by [`file_name_for`], with a number added if a
/// save of that name already exists.
///
/// # Errors
/// [`AppError::Save`] if no free name is found.
pub fn import_file_name(dir: &Path, source: &Path) -> Result<String, AppError> {
    let stem = source.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    let base = file_name_for(stem)
        .or_else(|_| file_name_for(&format!("Imported {stem}")))?
        .trim_end_matches(&format!(".{EXTENSION}"))
        .to_string();
    (1..1000)
        .map(|n| {
            if n == 1 {
                format!("{base}.{EXTENSION}")
            } else {
                format!("{base} {n}.{EXTENSION}")
            }
        })
        .find(|name| !dir.join(name).exists())
        .ok_or_else(|| AppError::Save("no free file name for the imported save".into()))
}

/// Adds the `.airsave` extension to an export destination that lacks it
/// (some platforms' save dialogs do not add it).
pub fn with_save_extension(path: PathBuf) -> PathBuf {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION)) {
        path
    } else {
        let mut name = path.into_os_string();
        name.push(format!(".{EXTENSION}"));
        PathBuf::from(name)
    }
}

fn now_unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Captures a game for saving.
pub fn snapshot(game: &Game) -> SaveGame {
    let world = game.session.world();
    let player = game.session.player();
    SaveGame {
        meta: SaveMeta {
            format_version: FORMAT_VERSION,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            scenario: game.scenario.clone(),
            airline_name: world.airline(player).map(|a| a.name.clone()).unwrap_or_default(),
            date: world.date,
            seed: world.seed,
            saved_at_unix_seconds: now_unix_seconds(),
            state_hash: world.state_hash().to_hex(),
        },
        world: world.clone(),
        reports: game.session.reports().to_vec(),
        pending: game.session.pending_commands(),
    }
}

/// Writes a save into `dir`, creating the folder if needed.
///
/// # Errors
/// [`AppError::Save`] if the folder or the file cannot be written.
pub fn write(dir: &Path, file_name: &str, save: &SaveGame) -> Result<(), AppError> {
    std::fs::create_dir_all(dir).map_err(|e| AppError::Save(e.to_string()))?;
    sim_save::write_save(&path_in(dir, file_name)?, save)?;
    Ok(())
}

/// Lists the readable saves in `dir`, newest first. Unreadable files are skipped.
pub fn list(dir: &Path) -> Vec<SaveSummary> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut saves: Vec<SaveSummary> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let file_name = entry.file_name().into_string().ok()?;
            let path = path_in(dir, &file_name).ok()?;
            let meta = sim_save::read_meta(&path).ok()?;
            Some(SaveSummary {
                is_autosave: file_name.starts_with("autosave-"),
                file_name,
                airline_name: meta.airline_name,
                scenario: meta.scenario,
                date: meta.date,
                saved_at_unix_seconds: meta.saved_at_unix_seconds,
            })
        })
        .collect();
    saves.sort_by(|a, b| {
        b.saved_at_unix_seconds
            .cmp(&a.saved_at_unix_seconds)
            .then_with(|| a.file_name.cmp(&b.file_name))
    });
    saves
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_cleaned() {
        assert_eq!(file_name_for(" My game: 1/2 ").ok(), Some("My game 12.airsave".into()));
        assert_eq!(file_name_for("../../x").ok(), Some("x.airsave".into()));
        assert!(file_name_for("  /// ").is_err());
        assert!(file_name_for("Autosave-1").is_err());
    }

    #[test]
    fn autosaves_rotate_over_three_slots() {
        let names: Vec<String> = (0..4).map(autosave_file_name).collect();
        assert_eq!(
            names,
            [
                "autosave-1.airsave",
                "autosave-2.airsave",
                "autosave-3.airsave",
                "autosave-1.airsave"
            ]
        );
    }

    #[test]
    fn imported_saves_get_a_free_name() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let source = Path::new("elsewhere/My game.airsave");
        assert_eq!(import_file_name(dir.path(), source)?, "My game.airsave");
        std::fs::write(dir.path().join("My game.airsave"), b"")?;
        assert_eq!(import_file_name(dir.path(), source)?, "My game 2.airsave");
        assert_eq!(
            import_file_name(dir.path(), Path::new("autosave-1.airsave"))?,
            "Imported autosave-1.airsave"
        );
        Ok(())
    }

    #[test]
    fn exports_get_the_save_extension() {
        assert_eq!(with_save_extension("a/b".into()), PathBuf::from("a/b.airsave"));
        assert_eq!(with_save_extension("a/b.airsave".into()), PathBuf::from("a/b.airsave"));
    }

    #[test]
    fn only_plain_save_names_resolve() {
        let dir = Path::new("saves");
        assert!(path_in(dir, "a.airsave").is_ok());
        assert!(path_in(dir, "../a.airsave").is_err());
        assert!(path_in(dir, "a.txt").is_err());
        assert!(path_in(dir, "sub/a.airsave").is_err());
    }
}
