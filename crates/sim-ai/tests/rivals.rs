//! Integration tests of AI airlines on the real base data.
//!
//! * Founding: AI airlines get distinct hubs and names, fleets and routes.
//! * A run of turns with the AI: deterministic, and AIs keep flying.
//! * Bankrupt AI airlines are listed for sale, can be bought, and dissolve.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use sim_ai::{AiConfig, RivalAi, found_rivals};
use sim_core::command::{Command, CommandError};
use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::{AircraftId, AirlineId};
use sim_core::report::{CommandOutcome, TurnEvent, TurnReport};
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::turn::{AiTurn, advance_month_with_ai};
use sim_core::world::{AircraftStatus, World};

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const AI_TOML: &str = include_str!("../../../data/ai_profiles.toml");
const US_EAST_TOML: &str = include_str!("../../../data/scenarios/us_east_hubs.toml");

fn data() -> &'static GameData {
    static DATA: OnceLock<GameData> = OnceLock::new();
    DATA.get_or_init(|| GameData::load(&SOURCES).unwrap())
}

fn ai() -> &'static RivalAi {
    static AI: OnceLock<RivalAi> = OnceLock::new();
    AI.get_or_init(|| RivalAi::new(AiConfig::from_toml(AI_TOML, data()).unwrap()))
}

fn world_with_rivals(count: u8) -> World {
    let scenario = Scenario::from_toml("us_east_hubs.toml", US_EAST_TOML).unwrap();
    let mut world = scenario.build_world(data(), scenario.seed).unwrap();
    found_rivals(&mut world, data(), ai().config(), count);
    world
}

fn run(world: &mut World, turns: u32) -> Vec<TurnReport> {
    let mut reports: Vec<TurnReport> = Vec::new();
    for _ in 0..turns {
        let turn = AiTurn {
            ai: ai(),
            last_report: reports.last(),
        };
        let report = advance_month_with_ai(world, data(), &[], turn, &mut |_| {});
        reports.push(report);
    }
    reports
}

#[test]
fn rivals_get_distinct_hubs_names_fleets_and_routes() {
    let world = world_with_rivals(10);
    assert_eq!(world.airlines.len(), 11);
    let mut hubs: Vec<_> = world
        .airlines
        .iter()
        .map(|a| data().airport_city[a.home_base.index()])
        .collect();
    let mut names: Vec<_> = world.airlines.iter().map(|a| a.name.clone()).collect();
    hubs.sort();
    hubs.dedup();
    names.sort();
    names.dedup();
    assert_eq!(hubs.len(), 11, "one hub city per airline");
    assert_eq!(names.len(), 11, "one name per airline");
    for a in world.airlines.iter().skip(1) {
        assert!(a.is_ai() && !a.is_player);
        let fleet = world.aircraft.iter().filter(|x| x.airline == a.id).count();
        let routes = world.open_routes(a.id).count();
        assert!(fleet >= 2, "{} has {fleet} aircraft", a.name);
        assert!(routes >= 3, "{} has {routes} routes", a.name);
    }
}

#[test]
fn twenty_is_the_most() {
    let world = world_with_rivals(30);
    assert_eq!(world.airlines.len(), 21);
}

#[test]
fn a_run_with_rivals_is_deterministic_and_rivals_keep_flying() {
    let mut a = world_with_rivals(6);
    let mut b = a.clone();
    let reports = run(&mut a, 24);
    run(&mut b, 24);
    assert_eq!(a.state_hash(), b.state_hash());
    let last = reports.last().unwrap();
    for r in &last.airlines {
        let airline = &a.airlines[r.airline.index()];
        eprintln!(
            "{:<24} {:>4} routes {:>3} aircraft LF {:>5} margin {:>6.1}% cash {:>8} M debt {:>6} M{}",
            airline.name,
            a.open_routes(airline.id).count(),
            r.active_aircraft,
            r.load_factor_bp,
            r.ledger.profit() as f64 * 100.0 / r.ledger.revenue().max(1) as f64,
            airline.cash_cents / 100_000_000,
            airline.debt_cents / 100_000_000,
            if airline.bankrupt { " BANKRUPT" } else { "" },
        );
    }
    assert!(!a.airlines[PLAYER.index()].bankrupt);
    let operating = a.airlines.iter().filter(|x| x.is_ai() && !x.bankrupt).count();
    assert!(operating >= 4, "only {operating} of 6 AI airlines still fly");
}

/// Runs turns with the AI, `commands` in the first one.
fn run_with(world: &mut World, turns: u32, commands: &[sim_core::command::Command]) -> Vec<TurnReport> {
    let mut reports: Vec<TurnReport> = Vec::new();
    for t in 0..turns {
        let turn = AiTurn {
            ai: ai(),
            last_report: reports.last(),
        };
        let now = if t == 0 { commands } else { &[] };
        reports.push(advance_month_with_ai(world, data(), now, turn, &mut |_| {}));
    }
    reports
}

/// A world with two AI airlines; the first is about to fail.
fn failing_rival() -> (World, AirlineId) {
    let mut world = world_with_rivals(2);
    let rival = AirlineId(1);
    // Far more than any lender would cover, wherever its hub is.
    world.airlines[rival.index()].cash_cents = -500_000_000_000;
    let rules = &data().rules.finance;
    run(&mut world, u32::from(rules.bankruptcy_after_negative_turns));
    (world, rival)
}

#[test]
fn a_failed_rival_is_listed_with_its_routes() {
    let (world, rival) = failing_rival();
    let a = &world.airlines[rival.index()];
    assert!(a.bankrupt);
    let sale = a.sale.as_ref().expect("listed for sale");
    assert_eq!(world.open_routes(rival).count(), 0, "a failed airline stops flying");
    assert!(!sale.routes.is_empty());
    assert_eq!(
        sale.until_turn,
        world.date.turn_index() - 1 + data().rules.finance.sale_listing_turns
    );
    assert!(sale.price_cents >= data().rules.finance.sale_min_price_cents);
}

#[test]
fn the_player_can_buy_a_failed_rival() {
    let (mut world, rival) = failing_rival();
    let sale = world.airlines[rival.index()].sale.clone().unwrap();
    let fleet: Vec<AircraftId> = world
        .aircraft
        .iter()
        .filter(|a| a.airline == rival && a.status != AircraftStatus::Gone)
        .map(|a| a.id)
        .collect();
    let before = world.airlines[PLAYER.index()].clone();
    let seller = world.airlines[rival.index()].clone();
    let buy = Command::BuyAirline {
        airline: PLAYER,
        target: rival,
    };
    let reports = run_with(&mut world, 1, std::slice::from_ref(&buy));
    let report = &reports[0];
    assert!(matches!(report.commands[0], CommandOutcome::Applied { .. }));
    assert!(report.events.contains(&TurnEvent::AirlineSold {
        airline: rival,
        buyer: PLAYER
    }));
    assert_eq!(
        report.airlines[PLAYER.index()].aircraft_purchases_cents,
        sale.price_cents
    );
    let player = &world.airlines[PLAYER.index()];
    assert_eq!(
        player.debt_cents,
        before.debt_cents
            + seller.debt_cents
            + (-seller.cash_cents).max(0)
            + report.airlines[PLAYER.index()].net_borrowing_cents
    );
    for id in fleet {
        assert_eq!(world.aircraft[id.index()].airline, PLAYER);
    }
    // Each route moves to the player, unless the player already flies it.
    for id in &sale.routes {
        let route = &world.routes[id.index()];
        let flown_already = world
            .open_routes(PLAYER)
            .any(|r| r.id != route.id && r.has_stops(&route.stops));
        assert!(route.airline == PLAYER && route.is_open || !route.is_open && flown_already);
    }
    assert!(sale.routes.iter().any(|id| world.routes[id.index()].is_open));
    let seller = &world.airlines[rival.index()];
    assert!(seller.dissolved && seller.sale.is_none());
    // Nobody can buy it twice.
    let mut again = world.clone();
    let error = sim_core::command::apply(&mut again, data(), &buy).unwrap_err();
    assert_eq!(error, CommandError::NotForSale(rival));
}

#[test]
fn an_unsold_rival_dissolves_when_its_listing_ends() {
    let (mut world, rival) = failing_rival();
    let turns = data().rules.finance.sale_listing_turns;
    let reports = run(&mut world, turns);
    let a = &world.airlines[rival.index()];
    assert!(a.dissolved && a.sale.is_none());
    assert!(
        reports
            .last()
            .unwrap()
            .events
            .contains(&TurnEvent::AirlineDissolved { airline: rival })
    );
    assert!(
        world
            .aircraft
            .iter()
            .filter(|x| x.airline == rival)
            .all(|x| x.status == AircraftStatus::Gone)
    );
    // The listing was open until the turn before.
    assert!(
        reports[..reports.len() - 1]
            .iter()
            .all(|r| !r.events.contains(&TurnEvent::AirlineDissolved { airline: rival }))
    );
}
