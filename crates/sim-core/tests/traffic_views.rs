//! The map's traffic views on the `us_east_hubs` scenario.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::AircraftId;
use sim_core::intel::airport_detail;
use sim_core::query::schedule;
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::schedule::MINUTES_PER_WEEK;
use sim_core::traffic::{LinkSupply, ScheduledFlight, airport_links, airport_traffic, flight_schedule};
use sim_core::world::World;

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const SCENARIO_TOML: &str = include_str!("../../../data/scenarios/us_east_hubs.toml");

fn start() -> (GameData, World) {
    let data = GameData::load(&SOURCES).unwrap();
    let scenario = Scenario::from_toml("us_east_hubs.toml", SCENARIO_TOML).unwrap();
    let world = scenario.build_world(&data, scenario.seed).unwrap();
    (data, world)
}

#[test]
fn airport_traffic_matches_the_airport_detail() {
    let (data, world) = start();
    let map = airport_traffic(&world, &data, PLAYER);
    for code in ["EWR", "SFO", "LHR", "BOS"] {
        let id = data.airport_id(code).unwrap();
        let traffic = map.airports.iter().find(|a| a.airport == id).unwrap();
        let detail = airport_detail(&world, &data, PLAYER, id, None).unwrap();
        assert_eq!(traffic.weekly_movements, detail.all_weekly_movements, "{code}");
        assert_eq!(traffic.own_weekly_movements, detail.own_weekly_movements, "{code}");
        // The two sum the same markets in a different order.
        assert!(
            traffic.city_monthly_demand.abs_diff(detail.city_monthly_demand) <= 1,
            "{code}"
        );
    }
    // The estimates of a city's airports add up to the city's demand.
    let new_york = data.airport_city[data.airport_id("EWR").unwrap().index()].unwrap();
    let airports = &data.city(new_york).airports;
    let parts: Vec<_> = map.airports.iter().filter(|a| airports.contains(&a.airport)).collect();
    let sum: u32 = parts.iter().map(|a| a.estimated_monthly_demand).sum();
    assert!(parts.len() > 1);
    assert!(sum.abs_diff(parts[0].city_monthly_demand) <= parts.len() as u32);
    let hub = data.airport_id("EWR").unwrap();
    let busiest = map.airports.iter().max_by_key(|a| a.weekly_movements).unwrap();
    assert_eq!(busiest.airport, hub);
    assert!(map.airports.iter().any(|a| a.busy_level == 0));
}

#[test]
fn airport_links_compare_seats_with_demand() {
    let (data, world) = start();
    let ewr = data.airport_id("EWR").unwrap();
    let view = airport_links(&world, &data, PLAYER, ewr).unwrap();
    assert!(view.links.is_sorted_by(|a, b| a.monthly_demand >= b.monthly_demand));
    for link in &view.links {
        assert_eq!(link.supply == LinkSupply::Unserved, link.monthly_seats == 0);
        assert!(link.own_monthly_seats <= link.monthly_seats);
        assert!(link.own_weekly_flights <= link.weekly_flights);
        assert!(!link.path_parts.is_empty());
    }
    // Every city the airport flies to is linked.
    for route in world.open_routes(PLAYER).filter(|r| r.origin() == ewr) {
        let link = view
            .links
            .iter()
            .find(|l| Some(&l.city) == route.stop_cities.last())
            .unwrap();
        assert!(link.weekly_flights >= 2 * route.weekly_round_trips());
    }
    assert!(view.links.iter().any(|l| l.supply == LinkSupply::Unserved));
}

#[test]
fn flight_schedule_lists_the_schedule_screens_legs() {
    let (data, world) = start();
    let view = flight_schedule(&world, &data, PLAYER, false);
    let legs: usize = schedule(&world, &data, PLAYER)
        .aircraft
        .iter()
        .map(|a| a.legs.len())
        .sum();
    assert_eq!(view.flights.len(), legs);
    assert!(legs > 1000);

    let ends = |f: &ScheduledFlight| {
        let path = &view.paths[f.path as usize];
        if f.is_reversed {
            (path.to, path.from)
        } else {
            (path.from, path.to)
        }
    };
    let mut by_aircraft: BTreeMap<AircraftId, Vec<&ScheduledFlight>> = BTreeMap::new();
    for f in &view.flights {
        assert!(f.departure_minute < MINUTES_PER_WEEK as u32);
        assert!(f.departure_minute <= f.takeoff_minute);
        assert!(f.takeoff_minute < f.landing_minute);
        assert!(f.landing_minute <= f.arrival_minute);
        assert!(f.aircraft_type_code.is_some());
        by_aircraft.entry(f.aircraft).or_default().push(f);
    }
    // An aircraft leaves from where it last arrived, also over the week's end.
    for flights in by_aircraft.values() {
        for (i, f) in flights.iter().enumerate() {
            let next = flights[(i + 1) % flights.len()];
            assert_eq!(ends(f).1, ends(next).0);
        }
    }
}

#[test]
fn flight_paths_run_between_their_airports() {
    let (data, world) = start();
    for path in flight_schedule(&world, &data, PLAYER, false).paths {
        assert!(path.from < path.to);
        let first = path.points[0];
        let from = data.airport(path.from).position;
        assert!((first[0] - from.lon_deg).abs() < 1e-3 && (first[1] - from.lat_deg).abs() < 1e-3);
        let last = path.points[path.points.len() - 1];
        let to = data.airport(path.to).position;
        assert!((last[1] - to.lat_deg).abs() < 1e-3);
        assert!(((last[0] - to.lon_deg).rem_euclid(360.0) + 180.0).rem_euclid(360.0) - 180.0 < 1e-3);
    }
}
