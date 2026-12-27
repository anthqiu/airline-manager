//! Integration tests of the M2 game session on the real base data.
//!
//! * The pending queue: submit, undo, redo, and a turn that applies every
//!   queued command exactly like `advance_month`.
//! * Buying and selling aircraft, including the cash bookkeeping invariant
//!   with capital flows.
//! * Quick estimates leave the session unchanged and react to fares.
//! * The screen queries on a custom start with a small leased fleet.
//! * The shipped sandbox start: no aircraft, and playable from there.
//! * Reports and command errors survive a JSON round trip (saves store them).

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use sim_core::cabin::Retrofits;
use sim_core::command::{Command, CommandError, RateField};
use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::{AircraftId, AirlineId, AirportId, RouteId};
use sim_core::query;
use sim_core::report::{CommandOutcome, TurnEvent, TurnReport};
use sim_core::scenario::{PLAYER, Scenario, ScenarioError, StartChoices};
use sim_core::session::{Session, SessionError};
use sim_core::turn::{NoAi, TurnStage, advance_month};
use sim_core::world::{AircraftStatus, Airline, RouteAssignment, World};

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const M1_TOML: &str = include_str!("fixtures/europe_test.toml");
const LEASED_START_TOML: &str = include_str!("fixtures/leased_start_test.toml");
const SANDBOX_TOML: &str = include_str!("../../../data/scenarios/sandbox_start.toml");

fn data() -> &'static GameData {
    static DATA: OnceLock<GameData> = OnceLock::new();
    DATA.get_or_init(|| GameData::load(&SOURCES).unwrap())
}

fn m1_world() -> World {
    let scenario = Scenario::from_toml("europe_test.toml", M1_TOML).unwrap();
    scenario.build_world(data(), scenario.seed).unwrap()
}

fn sandbox() -> Scenario {
    Scenario::from_toml("sandbox_start.toml", SANDBOX_TOML).unwrap()
}

fn airport(code: &str) -> AirportId {
    data().airport_id(code).unwrap()
}

fn type_id(code: &str) -> sim_core::ids::AircraftTypeId {
    data().aircraft_type_id(code).unwrap()
}

fn first_route(world: &World) -> RouteId {
    world.open_routes(PLAYER).next().unwrap().id
}

#[test]
fn undo_and_redo_rebuild_the_preview() {
    let data = data();
    let world = m1_world();
    let route = first_route(&world);
    let mut session = Session::new(world.clone(), PLAYER, Vec::new());
    let level = world.routes[route.index()].fare_levels_bp[3];
    let config = world.routes[route.index()].assignments[0].config;

    session
        .submit(
            data,
            Command::SetFareLevels {
                route,
                fare_levels_bp: [level + 500; 4],
            },
        )
        .unwrap();
    session
        .submit(
            data,
            Command::SetRouteFleet {
                route,
                assignments: vec![RouteAssignment {
                    config,
                    weekly_round_trips: 1,
                    seasonal: None,
                    fare_factor_bp: None,
                }],
            },
        )
        .unwrap();
    assert_eq!(session.preview().routes[route.index()].fare_levels_bp[3], level + 500);
    assert_eq!(session.world(), &world, "submitting never touches the committed world");

    assert!(session.undo(data));
    assert_eq!(session.pending().len(), 1);
    assert_ne!(session.preview().routes[route.index()].weekly_round_trips(), 1);
    assert!(session.can_redo());
    assert!(session.redo(data).unwrap());
    assert_eq!(session.preview().routes[route.index()].weekly_round_trips(), 1);

    assert!(session.undo(data));
    assert!(session.undo(data));
    assert!(!session.undo(data));
    assert_eq!(session.preview(), &world);

    // A new submission clears the redo stack.
    session.redo(data).unwrap();
    session
        .submit(
            data,
            Command::SetProtection {
                route,
                protection_bp: 0,
            },
        )
        .unwrap();
    assert!(!session.can_redo());
}

#[test]
fn rejected_commands_are_not_queued() {
    let data = data();
    let world = m1_world();
    let route = first_route(&world);
    let mut session = Session::new(world, PLAYER, Vec::new());
    let error = session
        .submit(
            data,
            Command::SetProtection {
                route,
                protection_bp: 20000,
            },
        )
        .unwrap_err();
    assert_eq!(
        error,
        SessionError::Command(CommandError::RateOutOfRange {
            field: RateField::Protection,
            max_bp: 10000
        })
    );
    assert!(session.pending().is_empty());
}

#[test]
fn commands_for_other_airlines_are_refused() {
    let data = data();
    let mut world = m1_world();
    let rival = AirlineId(1);
    world.airlines.push(Airline {
        id: rival,
        name: "Rival".into(),
        is_player: false,
        ..world.airlines[0].clone()
    });
    let mut session = Session::new(world, PLAYER, Vec::new());
    let error = session
        .submit(
            data,
            Command::Borrow {
                airline: rival,
                amount_cents: 100,
            },
        )
        .unwrap_err();
    assert_eq!(error, SessionError::NotPlayerCommand);
}

#[test]
fn ending_a_turn_matches_advance_month() {
    let data = data();
    let world = m1_world();
    let route = first_route(&world);
    let commands = vec![
        Command::SetFareLevels {
            route,
            fare_levels_bp: [world.routes[route.index()].fare_levels_bp[3] - 500; 4],
        },
        Command::LeaseAircraft {
            airline: PLAYER,
            aircraft_type: type_id("A19N"),
            term_turns: 24,
            age_years: 0,
            cabin: None,
            retrofits: Retrofits::default(),
        },
    ];
    let mut expected_world = world.clone();
    let expected = advance_month(&mut expected_world, data, &commands);

    let mut session = Session::new(world, PLAYER, Vec::new());
    for c in &commands {
        session.submit(data, c.clone()).unwrap();
    }
    let mut stages = Vec::new();
    let report = session.end_turn(data, &NoAi, &mut |s| stages.push(s)).clone();
    assert_eq!(report, expected);
    assert!(
        report
            .commands
            .iter()
            .all(|o| matches!(o, CommandOutcome::Applied { .. })),
        "queued commands are never rejected at turn end"
    );
    assert_eq!(session.world(), &expected_world);
    assert_eq!(session.preview(), &expected_world);
    assert!(session.pending().is_empty());
    assert_eq!(session.reports().len(), 1);
    assert_eq!(stages.len(), usize::from(TurnStage::COUNT));
    assert_eq!(stages.first(), Some(&TurnStage::Commands));
    assert_eq!(stages.last(), Some(&TurnStage::Report));
}

/// Cash at the end of a month equals cash at the start plus operating cash
/// flow, net borrowing and aircraft sales, minus aircraft purchases.
fn assert_cash_balances(before: i64, report: &TurnReport) {
    let a = &report.airlines[PLAYER.index()];
    assert_eq!(
        a.cash_cents,
        before + a.ledger.cash_flow() + a.net_borrowing_cents + a.aircraft_sales_cents - a.aircraft_purchases_cents,
        "cash balance in {:?}",
        report.date
    );
}

#[test]
fn bought_aircraft_are_paid_and_delivered() {
    let data = data();
    let terms = &data.rules.fleet;
    let n150 = type_id("A19N");
    let price = data.aircraft_type(n150).list_price_cents;
    let deposit = (price as f64 * terms.purchase_deposit_share).round() as i64;

    let mut session = Session::new(m1_world(), PLAYER, Vec::new());
    let cash_before = session.world().airlines[0].cash_cents;
    let applied = session
        .submit(
            data,
            Command::BuyAircraft {
                airline: PLAYER,
                aircraft_type: n150,
                age_years: 0,
                cabin: None,
                retrofits: Retrofits::default(),
            },
        )
        .unwrap()
        .clone();
    let id = applied.new_aircraft.unwrap();
    assert_eq!(session.preview().airlines[0].cash_cents, cash_before - deposit);

    let report = session.end_turn(data, &NoAi, &mut |_| {}).clone();
    assert_eq!(report.airlines[0].aircraft_purchases_cents, deposit);
    assert_cash_balances(cash_before, &report);

    for _ in 1..terms.new_delivery_turns {
        let before = session.world().airlines[0].cash_cents;
        let report = session.end_turn(data, &NoAi, &mut |_| {}).clone();
        assert_cash_balances(before, &report);
        assert!(matches!(
            session.world().aircraft[id.index()].status,
            AircraftStatus::OnOrder { .. }
        ));
    }
    let before = session.world().airlines[0].cash_cents;
    let report = session.end_turn(data, &NoAi, &mut |_| {}).clone();
    assert_cash_balances(before, &report);
    assert_eq!(report.airlines[0].aircraft_purchases_cents, price - deposit);
    assert!(report.events.contains(&TurnEvent::AircraftDelivered { aircraft: id }));
    assert!(report.events.contains(&TurnEvent::PurchaseBalancePaid {
        aircraft: id,
        cents: price - deposit
    }));
    assert_eq!(session.world().aircraft[id.index()].status, AircraftStatus::Active);
}

#[test]
fn used_aircraft_are_offered_only_within_their_age_range() {
    let data = data();
    let classic = type_id("B738");
    let t = data.aircraft_type(classic);
    assert!(!t.in_production);
    let mut session = Session::new(m1_world(), PLAYER, Vec::new());

    // Out of production: no new orders or new leases.
    for command in [
        Command::BuyAircraft {
            airline: PLAYER,
            aircraft_type: classic,
            age_years: 0,
            cabin: None,
            retrofits: Retrofits::default(),
        },
        Command::LeaseAircraft {
            airline: PLAYER,
            aircraft_type: classic,
            term_turns: 24,
            age_years: 0,
            cabin: None,
            retrofits: Retrofits::default(),
        },
    ] {
        let error = session.submit(data, command).unwrap_err();
        assert!(matches!(error, SessionError::Command(CommandError::NotInProduction(_))));
    }
    let error = session
        .submit(
            data,
            Command::BuyAircraft {
                airline: PLAYER,
                aircraft_type: classic,
                age_years: t.used_max_age_years + 1,
                cabin: None,
                retrofits: Retrofits::default(),
            },
        )
        .unwrap_err();
    assert!(matches!(
        error,
        SessionError::Command(CommandError::UsedAgeNotOffered { .. })
    ));

    // A used lease is cheaper than a new one and arrives with its age.
    let age_years = t.used_min_age_years + 2;
    let applied = session
        .submit(
            data,
            Command::LeaseAircraft {
                airline: PLAYER,
                aircraft_type: classic,
                term_turns: 24,
                age_years,
                cabin: None,
                retrofits: Retrofits::default(),
            },
        )
        .unwrap()
        .clone();
    let leased = &session.preview().aircraft[applied.new_aircraft.unwrap().index()];
    assert_eq!(leased.age_months, age_years * 12);
    match leased.ownership {
        sim_core::world::Ownership::DryLease {
            rent_cents_per_month, ..
        } => assert!(rent_cents_per_month < t.dry_lease_cents_per_month),
        other => panic!("unexpected ownership {other:?}"),
    }

    // A used purchase costs the book value at that age and arrives after the used delay.
    let applied = session
        .submit(
            data,
            Command::BuyAircraft {
                airline: PLAYER,
                aircraft_type: classic,
                age_years,
                cabin: None,
                retrofits: Retrofits::default(),
            },
        )
        .unwrap()
        .clone();
    let bought = session.preview().aircraft[applied.new_aircraft.unwrap().index()].clone();
    let price = sim_core::finance::book_value_at_age_cents(t, age_years * 12, &data.rules);
    assert!(price < t.list_price_cents);
    assert_eq!(
        bought.ownership,
        sim_core::world::Ownership::Owned {
            book_value_cents: price
        }
    );
    match bought.status {
        AircraftStatus::OnOrder { delivery_turn, .. } => assert_eq!(
            delivery_turn,
            session.world().date.turn_index() + data.rules.fleet.used_delivery_turns
        ),
        other => panic!("unexpected status {other:?}"),
    }
}

#[test]
fn buying_needs_the_deposit_in_cash() {
    let data = data();
    let mut world = m1_world();
    world.airlines[0].cash_cents = 1;
    let mut session = Session::new(world, PLAYER, Vec::new());
    let error = session
        .submit(
            data,
            Command::BuyAircraft {
                airline: PLAYER,
                aircraft_type: type_id("A19N"),
                age_years: 0,
                cabin: None,
                retrofits: Retrofits::default(),
            },
        )
        .unwrap_err();
    assert!(matches!(
        error,
        SessionError::Command(CommandError::NotEnoughCash { .. })
    ));
}

#[test]
fn selling_books_proceeds_and_the_loss() {
    let data = data();
    let world = m1_world();
    // The M1 fleet owns its N150s; sell one that is not needed after closing its routes.
    let owned = world
        .aircraft
        .iter()
        .find(|a| matches!(a.ownership, sim_core::world::Ownership::Owned { .. }))
        .unwrap();
    let id: AircraftId = owned.id;
    let book = match owned.ownership {
        sim_core::world::Ownership::Owned { book_value_cents } => book_value_cents,
        sim_core::world::Ownership::DryLease { .. } => unreachable!(),
    };
    let mut session = Session::new(world.clone(), PLAYER, Vec::new());
    // Free the aircraft: close every route of its type.
    for route in world.open_routes(PLAYER).filter(|r| r.is_flown_by(&owned.config())) {
        session.submit(data, Command::CloseRoute { route: route.id }).unwrap();
    }
    let cash_before = session.world().airlines[0].cash_cents;
    session.submit(data, Command::SellAircraft { aircraft: id }).unwrap();
    let proceeds = sim_core::command::sale_proceeds_cents(book, data);
    assert_eq!(session.preview().airlines[0].cash_cents, cash_before + proceeds);
    let report = session.end_turn(data, &NoAi, &mut |_| {}).clone();
    assert_eq!(report.airlines[0].aircraft_sales_cents, proceeds);
    assert_eq!(report.airlines[0].ledger.aircraft_sale_loss_cents, book - proceeds);
    assert_cash_balances(cash_before, &report);
    assert_eq!(session.world().aircraft[id.index()].status, AircraftStatus::Gone);

    // Sold aircraft cannot be sold again.
    let error = session
        .submit(data, Command::SellAircraft { aircraft: id })
        .unwrap_err();
    assert!(matches!(error, SessionError::Command(CommandError::UnknownAircraft(_))));
}

#[test]
fn estimates_react_to_fares_and_change_nothing() {
    let data = data();
    let world = m1_world();
    let route = first_route(&world);
    let session = Session::new(world.clone(), PLAYER, Vec::new());
    let (min, max) = sim_core::command::fare_level_band(data);

    let cheap = session
        .estimate(
            data,
            &Command::SetFareLevels {
                route,
                fare_levels_bp: [min; 4],
            },
            Some(route),
        )
        .unwrap();
    let dear = session
        .estimate(
            data,
            &Command::SetFareLevels {
                route,
                fare_levels_bp: [max; 4],
            },
            Some(route),
        )
        .unwrap();
    assert_eq!(cheap.route_before, dear.route_before);
    let (cheap_after, dear_after) = (cheap.route_after.unwrap(), dear.route_after.unwrap());
    assert!(cheap_after.passengers >= dear_after.passengers);
    assert_eq!(session.world(), &world);
    assert_eq!(session.preview(), &world);

    // The same estimate twice gives the same numbers.
    let again = session
        .estimate(
            data,
            &Command::SetFareLevels {
                route,
                fare_levels_bp: [min; 4],
            },
            Some(route),
        )
        .unwrap();
    assert_eq!(again, cheap);

    let error = session
        .estimate(
            data,
            &Command::SetFareLevels {
                route,
                fare_levels_bp: [max + 1; 4],
            },
            Some(route),
        )
        .unwrap_err();
    assert!(matches!(
        error,
        SessionError::Command(CommandError::FareLevelOutOfBand { .. })
    ));
}

#[test]
fn sandbox_start_takes_the_players_choices() {
    let data = data();
    let scenario = sandbox();
    let choices = StartChoices {
        airline_name: Some("  Test Air ".into()),
        home_base: Some(airport("SIN")),
        ai_airlines: None,
        random_events: Some(sim_core::events::EventFrequency::Off),
    };
    let world = scenario.build_world_with(data, 99, &choices).unwrap();
    assert_eq!(world.airlines[0].name, "Test Air");
    assert_eq!(world.airlines[0].home_base, airport("SIN"));
    assert_eq!(world.seed, 99);
    assert!(world.routes.is_empty());

    // M1 has fixed starting routes, so it refuses custom choices.
    let m1 = Scenario::from_toml("europe_test.toml", M1_TOML).unwrap();
    assert!(matches!(
        m1.build_world_with(data, 1, &choices),
        Err(ScenarioError::CustomStartNotAllowed)
    ));
}

#[test]
fn sandbox_start_has_no_aircraft_until_the_player_leases_one() {
    let data = data();
    let choices = StartChoices {
        airline_name: None,
        home_base: Some(airport("SIN")),
        ai_airlines: Some(0),
        random_events: Some(sim_core::events::EventFrequency::Off),
    };
    let world = sandbox().build_world_with(data, 5, &choices).unwrap();
    assert!(world.aircraft.is_empty());
    let mut session = Session::new(world, PLAYER, Vec::new());

    // Every fleet screen works with nothing to show.
    let stops = [airport("SIN"), airport("KUL")];
    let market = query::market_info(session.preview(), data, PLAYER, &stops).unwrap();
    assert!(market.problem.is_none() && market.configs.is_empty());
    assert!(query::fleet(session.preview(), data, PLAYER).is_empty());
    assert!(query::fleet_configs(session.preview(), data, PLAYER).is_empty());
    assert!(query::schedule(session.preview(), data, PLAYER).aircraft.is_empty());

    let lease = Command::LeaseAircraft {
        airline: PLAYER,
        aircraft_type: type_id("A19N"),
        term_turns: 24,
        age_years: 0,
        cabin: None,
        retrofits: Retrofits::default(),
    };
    session.submit(data, lease).unwrap();
    for _ in 0..data.rules.fleet.new_delivery_turns {
        session.end_turn(data, &NoAi, &mut |_| {});
    }

    // Once delivered, the aircraft can open the first route.
    let market = query::market_info(session.preview(), data, PLAYER, &stops).unwrap();
    assert_eq!(market.configs.len(), 1);
    assert_eq!(market.configs[0].available, 1);
    let open = Command::OpenRoute {
        airline: PLAYER,
        stops: stops.to_vec(),
        assignments: vec![RouteAssignment::new(market.configs[0].config.config, 7)],
        fare_levels_bp: None,
        service_preset: None,
    };
    session.submit(data, open).unwrap();
    session.end_turn(data, &NoAi, &mut |_| {});
    let report = query::monthly_report(session.world(), data, PLAYER, session.reports().last().unwrap()).unwrap();
    assert!(report.passengers > 0);
}

#[test]
fn queries_describe_a_new_network() {
    let data = data();
    let choices = StartChoices {
        airline_name: None,
        home_base: Some(airport("SIN")),
        ai_airlines: None,
        random_events: Some(sim_core::events::EventFrequency::Off),
    };
    let scenario = Scenario::from_toml("leased_start_test.toml", LEASED_START_TOML).unwrap();
    let world = scenario.build_world_with(data, 5, &choices).unwrap();
    let mut session = Session::new(world, PLAYER, Vec::new());

    let market = query::market_info(session.preview(), data, PLAYER, &[airport("SIN"), airport("KUL")]).unwrap();
    assert!(market.problem.is_none(), "{:?}", market.problem);
    assert_eq!(market.markets.len(), 1);
    assert!(market.markets[0].demand_out > 0 && market.markets[0].demand_back > 0);
    assert!(market.min_fare_level_bp < 10000 && market.max_fare_level_bp > 10000);
    let n150 = type_id("A19N");
    let fit = market
        .configs
        .iter()
        .find(|c| c.config.config.aircraft_type == n150)
        .unwrap();
    assert!(fit.available == 2 && fit.round_trips_per_aircraft_per_week > 0);
    // Only configurations the airline has are offered.
    assert!(market.configs.iter().all(|c| c.available > 0));
    let config = fit.config.config;

    let estimate = session
        .estimate(
            data,
            &Command::OpenRoute {
                airline: PLAYER,
                stops: vec![airport("SIN"), airport("KUL")],
                assignments: vec![RouteAssignment {
                    config,
                    weekly_round_trips: 14,
                    seasonal: None,
                    fare_factor_bp: None,
                }],
                fare_levels_bp: None,
                service_preset: None,
            },
            None,
        )
        .unwrap();
    assert!(estimate.route_before.is_none());
    assert!(estimate.route_after.unwrap().passengers > 0);

    let applied = session
        .submit(
            data,
            Command::OpenRoute {
                airline: PLAYER,
                stops: vec![airport("SIN"), airport("KUL")],
                assignments: vec![RouteAssignment {
                    config,
                    weekly_round_trips: 14,
                    seasonal: None,
                    fare_factor_bp: None,
                }],
                fare_levels_bp: None,
                service_preset: None,
            },
        )
        .unwrap()
        .clone();
    let route = applied.new_route.unwrap();
    assert!(session.pending_charges_cents() > 0);

    let rows = query::route_list(session.preview(), data, PLAYER, session.reports().last());
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].scheduled_round_trips, 14);
    assert!(rows[0].is_ramping_up);
    assert!(rows[0].last_month.is_none());

    let market = query::market_info(session.preview(), data, PLAYER, &[airport("KUL"), airport("SIN")]).unwrap();
    assert_eq!(market.existing_route, Some(route));
    assert_eq!(market.problem, Some(CommandError::DuplicateRoute(route)));

    let schedule = query::schedule(session.preview(), data, PLAYER);
    assert_eq!(schedule.aircraft.len(), 3);
    assert!(schedule.unscheduled.is_empty());
    let legs: usize = schedule.aircraft.iter().map(|a| a.legs.len()).sum();
    assert_eq!(legs, 28);
    for row in &schedule.aircraft {
        for pair in row.legs.windows(2) {
            assert!(pair[0].arrival_minute <= pair[1].departure_minute, "legs overlap");
            assert_eq!(pair[0].to_code, pair[1].from_code, "legs connect");
        }
    }

    let fleet = query::fleet(session.preview(), data, PLAYER);
    assert_eq!(fleet.len(), 3);
    assert!(
        fleet
            .iter()
            .all(|f| f.return_penalty_cents.is_some() && f.sale_proceeds_cents.is_none())
    );

    let overview = query::company_overview(session.preview(), data, PLAYER, session.pending_charges_cents()).unwrap();
    assert_eq!(overview.open_routes, 1);
    assert_eq!(overview.active_aircraft, 3);

    session.end_turn(data, &NoAi, &mut |_| {});
    let report = query::monthly_report(session.world(), data, PLAYER, &session.reports()[0]).unwrap();
    assert_eq!(report.routes.len(), 1);
    assert!(report.passengers > 0);
    assert_eq!(report.totals.profit_cents, report.ledger.profit());
    let detail = query::route_detail(session.preview(), data, PLAYER, route, session.reports()).unwrap();
    assert_eq!(detail.history.len(), 1);
    assert!(detail.row.last_month.is_some());
    assert_eq!(query::history(session.reports(), PLAYER).len(), 1);
}

#[test]
fn reports_and_errors_round_trip_through_json() {
    let data = data();
    let world = m1_world();
    let route = first_route(&world);
    let mut copy = world.clone();
    let report = advance_month(
        &mut copy,
        data,
        &[
            Command::SetProtection {
                route,
                protection_bp: 20000,
            },
            Command::Borrow {
                airline: PLAYER,
                amount_cents: 0,
            },
            Command::CloseRoute { route: RouteId(9999) },
        ],
    );
    let json = serde_json::to_string(&report).unwrap();
    let back: TurnReport = serde_json::from_str(&json).unwrap();
    assert_eq!(back, report);
    let commands = serde_json::to_string(&Command::SellAircraft {
        aircraft: AircraftId(3),
    })
    .unwrap();
    assert_eq!(commands, r#"{"type":"sell_aircraft","aircraft":3}"#);
}
