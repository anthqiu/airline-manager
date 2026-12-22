//! Which city each airport serves in the shipped data, and loading games
//! that were saved with another city list.

// Test fixtures panic on bad data.
#![allow(clippy::unwrap_used)]

use sim_core::game_data::{DataSources, GameData};
use sim_core::property::{CityAwareness, NamingRights};
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::session::Session;
use sim_core::turn::NoAi;

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const EUROPE_TOML: &str = include_str!("fixtures/europe_test.toml");

fn city_name<'a>(data: &'a GameData, airport: &str) -> &'a str {
    let city = data.airport_city[data.airport_id(airport).unwrap().index()].unwrap();
    &data.city(city).name
}

#[test]
fn airports_serve_a_city_of_their_own_country() {
    let data = GameData::load(&SOURCES).unwrap();
    let foreign: Vec<&str> = data
        .airports
        .iter()
        .filter(|a| data.airport_city[a.id.index()].is_some_and(|c| data.city(c).iso_country != a.iso_country))
        .map(|a| a.iata_code.as_str())
        .collect();
    // Basel's airport stands in France, Andorra's in Spain.
    assert_eq!(foreign, ["BSL", "LEU"]);
}

#[test]
fn airports_serve_their_own_city_rather_than_a_larger_neighbour() {
    let data = GameData::load(&SOURCES).unwrap();
    for (airport, city) in [
        ("HKG", "Hong Kong"),
        ("SZX", "Shenzhen"),
        ("MFM", "Macau"),
        ("ZUH", "Zhuhai"),
        ("HUZ", "Huizhou"),
        ("ICN", "Seoul"),
        ("JNB", "Johannesburg"),
        ("BZV", "Brazzaville"),
        ("FUE", "Puerto del Rosario"),
        // Secondary airports of a large city still serve it.
        ("LTN", "London"),
        ("EWR", "New York"),
    ] {
        assert_eq!(city_name(&data, airport), city, "{airport}");
    }
}

#[test]
fn a_game_saved_with_another_city_list_plays_on() {
    let data = GameData::load(&SOURCES).unwrap();
    // The list of an imaginary older version: without the first 100 cities
    // the fixture does not need, so that every later ID differs.
    let scenario = Scenario::from_toml("europe_test.toml", EUROPE_TOML).unwrap();
    let used: Vec<_> = scenario
        .build_world(&data, 1)
        .unwrap()
        .routes
        .iter()
        .flat_map(|r| r.stop_cities.clone())
        .collect();
    let mut skipped = 0;
    let mut old_csv = String::new();
    for (line, text) in SOURCES.cities_csv.lines().enumerate() {
        let is_used = line == 0 || used.iter().any(|c| c.index() == line - 1);
        if !is_used && skipped < 100 {
            skipped += 1;
            continue;
        }
        old_csv.push_str(text);
        old_csv.push('\n');
    }
    let old = GameData::load(&DataSources {
        cities_csv: &old_csv,
        ..SOURCES
    })
    .unwrap();

    let mut world = scenario.build_world(&old, 1).unwrap();
    let home = world.routes[0].stop_cities[0];
    let home_code = old.city(home).code.clone();
    let airline = &mut world.airlines[PLAYER.index()];
    airline.awareness = vec![CityAwareness {
        city: home,
        level_bp: 5000,
    }];
    airline.naming_rights = vec![NamingRights {
        city: home,
        until_turn: 60,
        fee_cents_per_month: 100,
    }];
    let mut session = Session::new(world, PLAYER, Vec::new());
    session.end_turn(&old, &NoAi, &mut |_| {});

    let (mut restored, dropped) = Session::restore(
        session.world().clone(),
        PLAYER,
        session.reports().to_vec(),
        &[],
        &old.city_codes(),
        &data,
    );
    assert_eq!(dropped, 0);
    let airline = &restored.world().airlines[PLAYER.index()];
    assert_eq!(data.city(airline.awareness[0].city).code, home_code);
    assert_eq!(data.city(airline.naming_rights[0].city).code, home_code);
    for route in &restored.world().routes {
        for (stop, city) in route.stops.iter().zip(&route.stop_cities) {
            assert_eq!(data.airport_city[stop.index()], Some(*city));
        }
    }
    for route in &restored.reports()[0].routes {
        for m in &route.markets {
            let market = data.market(m.market);
            let from = route.stops[usize::from(m.from_stop)];
            assert_eq!(data.airport_city[from.index()], Some(market.origin));
        }
    }
    let carried = restored.end_turn(&data, &NoAi, &mut |_| {}).routes[0].markets.len();
    assert!(carried > 0);
}
