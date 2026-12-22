//! The airport-business VP: builds a lounge and sponsors the stadium in its
//! home city when the traffic is there, and sells property at an airport
//! the airline stopped flying to. Leased start at London Heathrow.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use sim_ai::{AiConfig, RivalAi};
use sim_core::command::{Command, apply};
use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::AirportId;
use sim_core::property::PropertyKind;
use sim_core::report::TurnReport;
use sim_core::scenario::{PLAYER, Scenario, StartChoices};
use sim_core::turn::{AiTurn, advance_month_with_ai};
use sim_core::vp::{VpPlan, VpRole};
use sim_core::world::{RouteAssignment, World};

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const AI_TOML: &str = include_str!("../../../data/ai_profiles.toml");
const LEASED_START_TOML: &str = include_str!("../../sim-core/tests/fixtures/leased_start_test.toml");

fn data() -> &'static GameData {
    static DATA: OnceLock<GameData> = OnceLock::new();
    DATA.get_or_init(|| GameData::load(&SOURCES).unwrap())
}

fn airport(code: &str) -> AirportId {
    data().airport_id(code).unwrap()
}

/// The leased start at Heathrow flying daily to Paris, no AI airlines,
/// with an airport-business VP.
fn heathrow() -> World {
    let scenario = Scenario::from_toml("leased_start_test.toml", LEASED_START_TOML).unwrap();
    let choices = StartChoices {
        airline_name: None,
        home_base: Some(airport("LHR")),
        ai_airlines: Some(0),
        random_events: Some(sim_core::events::EventFrequency::Off),
    };
    let mut world = scenario.build_world_with(data(), 11, &choices).unwrap();
    let a19n = data().aircraft_type_id("A19N").unwrap();
    let config = world
        .aircraft
        .iter()
        .find(|a| a.aircraft_type == a19n)
        .unwrap()
        .config();
    let open = Command::OpenRoute {
        airline: PLAYER,
        stops: vec![airport("LHR"), airport("CDG")],
        assignments: vec![RouteAssignment::new(config, 7)],
        fare_levels_bp: None,
        service_preset: None,
    };
    apply(&mut world, data(), &open).unwrap();
    let hire = Command::HireVp {
        airline: PLAYER,
        role: VpRole::AirportBusiness,
        skill: 5,
        plan: VpPlan::Salary,
    };
    apply(&mut world, data(), &hire).unwrap();
    world
}

fn run(world: &mut World, ai: &RivalAi, turns: u32) -> Vec<TurnReport> {
    let mut reports: Vec<TurnReport> = Vec::new();
    for _ in 0..turns {
        let turn = AiTurn {
            ai,
            last_report: reports.last(),
        };
        reports.push(advance_month_with_ai(world, data(), &[], turn, &mut |_| {}));
    }
    reports
}

/// The AI profiles with the `[business]` thresholds lowered to suit a
/// one-route airline whose cabins have no first or business class.
fn small_airline_ai() -> RivalAi {
    let toml = AI_TOML
        .replace("lounge_min_premium = 3000", "lounge_min_premium = 0")
        .replace("sell_lounge_below_premium = 800", "sell_lounge_below_premium = 0")
        .replace("naming_min_passengers = 150000", "naming_min_passengers = 1000")
        .replace("naming_max_revenue_bp = 150", "naming_max_revenue_bp = 10000");
    RivalAi::new(AiConfig::from_toml(&toml, data()).unwrap())
}

#[test]
fn the_vp_builds_a_home_lounge_and_sponsors_the_home_stadium() {
    let mut world = heathrow();
    run(&mut world, &small_airline_ai(), 3);
    let airline = &world.airlines[PLAYER.index()];
    assert!(
        airline
            .properties
            .iter()
            .any(|p| p.kind == PropertyKind::Lounge && p.airport == airport("LHR")),
        "{:?}",
        airline.properties
    );
    let london = data().airport_city[airport("LHR").index()].unwrap();
    assert!(airline.naming_rights.iter().any(|n| n.city == london));
}

#[test]
fn the_vp_sells_property_where_the_airline_stopped_flying() {
    let mut world = heathrow();
    let build = Command::BuildProperty {
        airline: PLAYER,
        airport: airport("CDG"),
        property: PropertyKind::Retail,
    };
    apply(&mut world, data(), &build).unwrap();
    let route = world.open_routes(PLAYER).next().unwrap().id;
    apply(&mut world, data(), &Command::CloseRoute { route }).unwrap();
    let reports = run(&mut world, &small_airline_ai(), 2);
    let sold = reports.iter().flat_map(|r| &r.vp_actions).any(|a| {
        a.role == VpRole::AirportBusiness
            && matches!(
                a.command,
                Command::SellProperty {
                    property: PropertyKind::Retail,
                    ..
                }
            )
    });
    assert!(sold);
    assert!(world.airlines[PLAYER.index()].properties.is_empty());
}
