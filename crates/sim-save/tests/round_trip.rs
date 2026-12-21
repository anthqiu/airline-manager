//! Save files round-trip a game exactly: a game saved, loaded and played on
//! gives the same state hashes as one played without interruption.

// Test fixtures panic on bad data.
#![allow(clippy::unwrap_used)]

use sim_core::command::Command;
use sim_core::game_data::{DataSources, GameData};
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::session::Session;
use sim_core::turn::NoAi;
use sim_core::world::RouteAssignment;
use sim_save::{FORMAT_VERSION, SaveError, SaveGame, SaveMeta, read_meta, read_save, write_save};

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const M1_TOML: &str = include_str!("../../sim-core/tests/fixtures/europe_test.toml");

fn save_of(session: &Session) -> SaveGame {
    SaveGame {
        meta: SaveMeta {
            format_version: FORMAT_VERSION,
            app_version: "test".into(),
            scenario: "europe_test".into(),
            airline_name: session.world().airlines[0].name.clone(),
            date: session.world().date,
            seed: session.world().seed,
            saved_at_unix_seconds: 1_700_000_000,
            state_hash: session.world().state_hash().to_hex(),
        },
        world: session.world().clone(),
        reports: session.reports().to_vec(),
        pending: session.pending_commands(),
    }
}

#[test]
fn a_loaded_game_plays_on_identically() {
    let data = GameData::load(&SOURCES).unwrap();
    let scenario = Scenario::from_toml("europe_test.toml", M1_TOML).unwrap();
    let world = scenario.build_world(&data, scenario.seed).unwrap();
    let mut session = Session::new(world, PLAYER, Vec::new());
    for _ in 0..6 {
        session.end_turn(&data, &NoAi, &mut |_| {});
    }
    let route = session.world().open_routes(PLAYER).next().unwrap();
    let assignments = vec![RouteAssignment {
        config: route.assignments[0].config,
        weekly_round_trips: 3,
        seasonal: None,
        fare_factor_bp: None,
    }];
    let route = route.id;
    session
        .submit(&data, Command::SetRouteFleet { route, assignments })
        .unwrap();

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("game.airsave");
    write_save(&path, &save_of(&session)).unwrap();
    assert!(!dir.path().join("game.airsave.tmp").exists());

    let meta = read_meta(&path).unwrap();
    assert_eq!(meta.date, session.world().date);
    assert_eq!(meta.scenario, "europe_test");
    let loaded = read_save(&path).unwrap();
    assert_eq!(loaded.world, *session.world());
    assert_eq!(loaded.reports, session.reports());
    assert_eq!(loaded.pending, session.pending_commands());

    let (mut restored, dropped) = Session::restore(loaded.world, PLAYER, loaded.reports, &loaded.pending, &data);
    assert_eq!(dropped, 0);
    assert_eq!(restored.preview(), session.preview());
    for _ in 0..6 {
        session.end_turn(&data, &NoAi, &mut |_| {});
        restored.end_turn(&data, &NoAi, &mut |_| {});
        assert_eq!(restored.world().state_hash(), session.world().state_hash());
    }

    // Saving over an existing file replaces it.
    write_save(&path, &save_of(&session)).unwrap();
    assert_eq!(read_meta(&path).unwrap().date, session.world().date);
}

#[test]
fn damaged_and_foreign_files_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("not-a-save.airsave");
    std::fs::write(&path, b"hello").unwrap();
    assert!(read_save(&path).is_err());

    let data = GameData::load(&SOURCES).unwrap();
    let scenario = Scenario::from_toml("europe_test.toml", M1_TOML).unwrap();
    let session = Session::new(scenario.build_world(&data, 1).unwrap(), PLAYER, Vec::new());
    let path = dir.path().join("future.airsave");
    write_save(&path, &save_of(&session)).unwrap();
    {
        let conn = rusqlite_for_test(&path);
        conn.execute("UPDATE meta SET value = '999' WHERE key = 'format_version'", [])
            .unwrap();
    }
    assert!(matches!(read_save(&path), Err(SaveError::TooNew { found: 999, .. })));

    // Version 1 saves predate cabin configurations and are refused.
    let path = dir.path().join("old.airsave");
    write_save(&path, &save_of(&session)).unwrap();
    {
        let conn = rusqlite_for_test(&path);
        conn.execute("UPDATE meta SET value = '1' WHERE key = 'format_version'", [])
            .unwrap();
    }
    assert!(matches!(read_save(&path), Err(SaveError::TooOld { found: 1, .. })));

    let path = dir.path().join("tampered.airsave");
    write_save(&path, &save_of(&session)).unwrap();
    {
        let conn = rusqlite_for_test(&path);
        conn.execute("UPDATE meta SET value = 'abc' WHERE key = 'state_hash'", [])
            .unwrap();
    }
    assert!(matches!(read_save(&path), Err(SaveError::Corrupt(_))));
}

#[test]
fn version_2_saves_get_one_fare_level_per_cabin_class() {
    let data = GameData::load(&SOURCES).unwrap();
    let scenario = Scenario::from_toml("europe_test.toml", M1_TOML).unwrap();
    let mut session = Session::new(scenario.build_world(&data, 1).unwrap(), PLAYER, Vec::new());
    let route = session.world().open_routes(PLAYER).next().unwrap().id;
    session
        .submit(
            &data,
            Command::SetFareLevels {
                route,
                fare_levels_bp: [11000; 4],
            },
        )
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v2.airsave");
    write_save(&path, &save_of(&session)).unwrap();

    // Rewrite it as version 2 wrote it: one fare level per route and the
    // old command name, with the state hash of that world.
    {
        let conn = rusqlite_for_test(&path);
        let mut world = session.world().clone();
        world.routes[route.index()].fare_levels_bp = [9000; 4];
        let mut json = serde_json::to_value(&world).unwrap();
        for r in json["routes"].as_array_mut().unwrap() {
            let level = r["fare_levels_bp"][0].clone();
            let object = r.as_object_mut().unwrap();
            object.remove("fare_levels_bp");
            object.insert("fare_level_bp".into(), level);
        }
        let bytes = serde_json::to_vec(&json).unwrap();
        let hash = sim_core::hash::StateHash::of_world_json(&bytes).to_hex();
        let blob = zstd::encode_all(bytes.as_slice(), 3).unwrap();
        conn.execute("UPDATE snapshot SET world = ?1 WHERE id = 1", [blob])
            .unwrap();
        conn.execute("UPDATE meta SET value = ?1 WHERE key = 'state_hash'", [hash])
            .unwrap();
        conn.execute("UPDATE meta SET value = '2' WHERE key = 'format_version'", [])
            .unwrap();
        let command = format!(
            r#"{{"type":"set_fare_level","route":{},"fare_level_bp":11000}}"#,
            route.0
        );
        conn.execute("UPDATE pending_command SET command = ?1 WHERE seq = 0", [command])
            .unwrap();
    }

    let loaded = read_save(&path).unwrap();
    assert_eq!(loaded.meta.format_version, FORMAT_VERSION);
    assert_eq!(loaded.world.routes[route.index()].fare_levels_bp, [9000; 4]);
    assert_eq!(
        loaded.pending,
        vec![Command::SetFareLevels {
            route,
            fare_levels_bp: [11000; 4],
        }]
    );
}

fn rusqlite_for_test(path: &std::path::Path) -> rusqlite::Connection {
    rusqlite::Connection::open(path).unwrap()
}
