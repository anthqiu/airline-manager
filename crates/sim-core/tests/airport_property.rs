//! Integration tests of airport property, stadium naming rights and brand
//! awareness, on the real base data and the sandbox start with Singapore as
//! home base flying to Kuala Lumpur.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use sim_core::command::{Command, CommandError, apply};
use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::{AirportId, CityId};
use sim_core::property::{self, PropertyKind};
use sim_core::report::{TurnEvent, TurnReport};
use sim_core::scenario::{PLAYER, Scenario, StartChoices};
use sim_core::turn::advance_month;
use sim_core::world::{RouteAssignment, World};

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const SANDBOX_TOML: &str = include_str!("../../../data/scenarios/sandbox_start.toml");

fn data() -> &'static GameData {
    static DATA: OnceLock<GameData> = OnceLock::new();
    DATA.get_or_init(|| GameData::load(&SOURCES).unwrap())
}

fn airport(code: &str) -> AirportId {
    data().airport_id(code).unwrap()
}

fn city_of(code: &str) -> CityId {
    data().airport_city[airport(code).index()].unwrap()
}

/// The sandbox start in Singapore with a daily A19N route to Kuala Lumpur.
fn singapore() -> World {
    let scenario = Scenario::from_toml("sandbox_start.toml", SANDBOX_TOML).unwrap();
    let choices = StartChoices {
        airline_name: None,
        home_base: Some(airport("SIN")),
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
    apply(
        &mut world,
        data(),
        &Command::OpenRoute {
            airline: PLAYER,
            stops: vec![airport("SIN"), airport("KUL")],
            assignments: vec![RouteAssignment::new(config, 7)],
            fare_levels_bp: None,
            service_preset: None,
        },
    )
    .unwrap();
    world
}

fn build(kind: PropertyKind, code: &str) -> Command {
    Command::BuildProperty {
        airline: PLAYER,
        airport: airport(code),
        property: kind,
    }
}

fn run(world: &mut World, turns: u32) -> Vec<TurnReport> {
    (0..turns).map(|_| advance_month(world, data(), &[])).collect()
}

#[test]
fn a_lounge_is_paid_now_opens_later_and_then_costs_upkeep() {
    let data = data();
    let mut world = singapore();
    let cash = world.airlines[PLAYER.index()].cash_cents;
    let cost = property::build_cost_cents(PropertyKind::Lounge, data.airport(airport("SIN")), &data.rules);
    let first = advance_month(&mut world, data, &[build(PropertyKind::Lounge, "SIN")]);
    let report = &first.airlines[PLAYER.index()];
    assert_eq!(report.aircraft_purchases_cents, cost);
    assert_eq!(report.ledger.property_cents, 0, "not open yet");
    assert_eq!(
        world.airlines[PLAYER.index()].cash_cents,
        cash - cost + report.ledger.cash_flow(),
        "the price left the cash when the command was applied"
    );

    let build_turns = data.rules.property.lounge.build_turns;
    let reports = run(&mut world, build_turns);
    let opened = reports.iter().flat_map(|r| &r.events).any(|e| {
        matches!(e, TurnEvent::PropertyOpened { airline, property: PropertyKind::Lounge, .. } if *airline == PLAYER)
    });
    assert!(opened);
    let last = reports.last().unwrap();
    let lounge = last.properties.iter().find(|p| p.kind == PropertyKind::Lounge).unwrap();
    assert!(lounge.costs_cents >= data.rules.property.lounge.upkeep_cents_per_month[0]);
    assert!(lounge.depreciation_cents > 0);
    let ledger = &last.airlines[PLAYER.index()].ledger;
    assert_eq!(ledger.property_cents, lounge.costs_cents);
    let p = world.airlines[PLAYER.index()].properties[0];
    assert_eq!(p.book_value_cents, cost - lounge.depreciation_cents);
}

#[test]
fn property_needs_a_route_and_one_of_each_kind() {
    let data = data();
    let mut world = singapore();
    assert_eq!(
        apply(&mut world, data, &build(PropertyKind::Hotel, "LHR")),
        Err(CommandError::AirportNotServed(airport("LHR")))
    );
    apply(&mut world, data, &build(PropertyKind::Retail, "KUL")).unwrap();
    assert_eq!(
        apply(&mut world, data, &build(PropertyKind::Retail, "KUL")),
        Err(CommandError::PropertyExists(airport("KUL")))
    );
}

#[test]
fn a_concession_earns_a_margin_per_passenger_and_sells_at_the_resale_share() {
    let data = data();
    let mut world = singapore();
    apply(&mut world, data, &build(PropertyKind::Retail, "SIN")).unwrap();
    let reports = run(&mut world, data.rules.property.retail.build_turns + 1);
    let last = reports.last().unwrap();
    let retail = last.properties.iter().find(|p| p.kind == PropertyKind::Retail).unwrap();
    let seen = last
        .airport_passengers
        .iter()
        .find(|p| p.airline == PLAYER && p.airport == airport("SIN"))
        .unwrap();
    assert!(seen.departing > 0);
    assert_eq!(retail.customers, seen.departing);
    let margin =
        (data.rules.property.retail.cents_per_passenger as f64 * data.city(city_of("SIN")).income_index).round() as i64;
    assert_eq!(retail.revenue_cents, i64::from(seen.departing) * margin);

    let book = world.airlines[PLAYER.index()].properties[0].book_value_cents;
    let sell = Command::SellProperty {
        airline: PLAYER,
        airport: airport("SIN"),
        property: PropertyKind::Retail,
    };
    let report = advance_month(&mut world, data, &[sell]);
    let proceeds = (book as f64 * data.rules.property.resale_share).round() as i64;
    let r = &report.airlines[PLAYER.index()];
    assert_eq!(r.aircraft_sales_cents, proceeds);
    assert_eq!(r.ledger.property_sale_loss_cents, book - proceeds);
    assert!(world.airlines[PLAYER.index()].properties.is_empty());
}

#[test]
fn naming_rights_raise_awareness_and_passengers_in_that_city_only() {
    let data = data();
    let singapore_city = city_of("SIN");
    let buy = Command::BuyNamingRights {
        airline: PLAYER,
        city: singapore_city,
    };
    let mut plain = singapore();
    let mut sponsored = singapore();
    apply(&mut sponsored, data, &buy).unwrap();
    assert!(matches!(
        apply(&mut sponsored, data, &buy),
        Err(CommandError::NamingRightsTaken { holder, .. }) if holder == PLAYER
    ));
    let without = run(&mut plain, 8);
    let with = run(&mut sponsored, 8);

    let fee = property::naming_fee_cents(data.city(singapore_city), &data.rules);
    assert_eq!(with[0].airlines[PLAYER.index()].ledger.sponsorship_cents, fee);
    let level = sponsored.airlines[PLAYER.index()]
        .awareness
        .iter()
        .find(|a| a.city == singapore_city)
        .unwrap()
        .level_bp;
    assert!(level > 5000, "awareness grows toward the target: {level}");
    assert!(plain.airlines[PLAYER.index()].awareness.is_empty());

    // Same seed and schedule: only the awareness differs. Passengers from
    // Singapore rise, passengers from Kuala Lumpur do not.
    let from = |reports: &[TurnReport], code: &str| -> u32 {
        reports
            .iter()
            .flat_map(|r| &r.airport_passengers)
            .filter(|p| p.airline == PLAYER && p.airport == airport(code))
            .map(|p| p.departing)
            .sum()
    };
    assert!(from(&with, "SIN") > from(&without, "SIN"));
    assert_eq!(from(&with, "KUL"), from(&without, "KUL"));

    // Ending early costs the cancel share of the fees still due; awareness then fades.
    let turn = sponsored.date.turn_index();
    let contract = sponsored.airlines[PLAYER.index()].naming_rights[0];
    let end = Command::EndNamingRights {
        airline: PLAYER,
        city: singapore_city,
    };
    let report = advance_month(&mut sponsored, data, &[end]);
    assert_eq!(
        report.airlines[PLAYER.index()].ledger.sponsorship_cents,
        property::cancel_cost_cents(&contract, turn, &data.rules)
    );
    let faded = sponsored.airlines[PLAYER.index()]
        .awareness
        .iter()
        .find(|a| a.city == singapore_city)
        .unwrap()
        .level_bp;
    assert!(faded < level);
}

#[test]
fn naming_rights_end_with_their_term() {
    let data = data();
    let mut world = singapore();
    // The fees outlast the sandbox airline's cash; keep it flying.
    world.settings.bankruptcy_enabled = false;
    let buy = Command::BuyNamingRights {
        airline: PLAYER,
        city: city_of("SIN"),
    };
    apply(&mut world, data, &buy).unwrap();
    let term = data.rules.property.naming.term_turns;
    let reports = run(&mut world, term);
    assert!(
        reports
            .iter()
            .all(|r| r.airlines[PLAYER.index()].ledger.sponsorship_cents > 0)
    );
    let ended = reports
        .last()
        .unwrap()
        .events
        .iter()
        .any(|e| matches!(e, TurnEvent::NamingRightsEnded { airline, .. } if *airline == PLAYER));
    assert!(ended);
    assert!(world.airlines[PLAYER.index()].naming_rights.is_empty());
    assert_eq!(property::naming_holder(&world, city_of("SIN")), None);
}

#[test]
fn small_or_unserved_cities_have_no_stadium_for_the_airline() {
    let data = data();
    let mut world = singapore();
    assert_eq!(
        apply(
            &mut world,
            data,
            &Command::BuyNamingRights {
                airline: PLAYER,
                city: city_of("LHR"),
            }
        ),
        Err(CommandError::CityNotServed(city_of("LHR")))
    );
    let small = data
        .cities
        .iter()
        .find(|c| c.population_thousands < data.rules.property.naming.min_population_thousands)
        .unwrap();
    assert_eq!(
        apply(
            &mut world,
            data,
            &Command::BuyNamingRights {
                airline: PLAYER,
                city: small.id,
            }
        ),
        Err(CommandError::NoStadium(small.id))
    );
}

#[test]
fn the_property_screen_lists_options_and_stadiums() {
    let data = data();
    let mut world = singapore();
    let reports = run(&mut world, 1);
    let view = property::property_overview(&world, data, PLAYER, reports.last()).unwrap();
    let codes: Vec<&str> = view.airports.iter().map(|a| a.iata_code.as_str()).collect();
    assert!(codes.contains(&"SIN") && codes.contains(&"KUL"));
    assert_eq!(view.airports[0].options.len(), PropertyKind::ALL.len());
    assert!(
        view.stadiums
            .iter()
            .any(|s| s.city == city_of("SIN") && s.holder.is_none())
    );
}
