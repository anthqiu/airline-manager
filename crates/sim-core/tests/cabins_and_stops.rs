//! Integration tests of cabin configurations, retrofits, multi-stop routes
//! and routes flown by several configurations, on the real base data and
//! the leased start with Singapore as home base.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use sim_core::cabin::{AircraftConfig, CabinClass, LayoutPreset, LayoutPurpose, Retrofits, preset_layout, total_seats};
use sim_core::calendar::departures_in_month;
use sim_core::command::{Applied, Command, CommandError, apply, delivery_turns};
use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::{AircraftTypeId, AirportId, RouteId};
use sim_core::query;
use sim_core::report::{CommandOutcome, TurnEvent};
use sim_core::scenario::{PLAYER, Scenario, StartChoices};
use sim_core::turn::advance_month;
use sim_core::world::{AircraftStatus, RouteAssignment, RouteClass, World};

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const LEASED_START_TOML: &str = include_str!("fixtures/leased_start_test.toml");

fn data() -> &'static GameData {
    static DATA: OnceLock<GameData> = OnceLock::new();
    DATA.get_or_init(|| GameData::load(&SOURCES).unwrap())
}

fn airport(code: &str) -> AirportId {
    data().airport_id(code).unwrap()
}

fn type_id(code: &str) -> AircraftTypeId {
    data().aircraft_type_id(code).unwrap()
}

/// The leased start based in Singapore: two leased A19Ns and one AT76.
fn singapore() -> World {
    let scenario = Scenario::from_toml("leased_start_test.toml", LEASED_START_TOML).unwrap();
    let choices = StartChoices {
        airline_name: None,
        home_base: Some(airport("SIN")),
        ai_airlines: None,
        random_events: Some(sim_core::events::EventFrequency::Off),
    };
    scenario.build_world_with(data(), 11, &choices).unwrap()
}

fn config_of(world: &World, code: &str) -> AircraftConfig {
    let t = type_id(code);
    world.aircraft.iter().find(|a| a.aircraft_type == t).unwrap().config()
}

fn open(world: &mut World, stops: &[&str], assignments: Vec<RouteAssignment>) -> Result<RouteId, CommandError> {
    let applied = apply(
        world,
        data(),
        &Command::OpenRoute {
            airline: PLAYER,
            stops: stops.iter().map(|s| airport(s)).collect(),
            assignments,
            fare_levels_bp: None,
            service_preset: None,
        },
    )?;
    Ok(applied.new_route.unwrap())
}

fn lease(world: &mut World, code: &str, preset: Option<LayoutPreset>, retrofits: Retrofits) -> Applied {
    let t = data().aircraft_type(type_id(code));
    apply(
        world,
        data(),
        &Command::LeaseAircraft {
            airline: PLAYER,
            aircraft_type: t.id,
            term_turns: 24,
            age_years: 0,
            cabin: preset.map(|p| preset_layout(t, p, &data().rules)),
            retrofits,
        },
    )
    .unwrap()
}

#[test]
fn deliveries_depend_on_the_contract_and_the_age() {
    let data = data();
    assert_eq!(delivery_turns(true, 0, data), 3);
    assert_eq!(delivery_turns(true, 5, data), 0);
    assert_eq!(delivery_turns(false, 5, data), 1);
    assert_eq!(delivery_turns(false, 0, data), 3);

    let mut world = singapore();
    let id = lease(&mut world, "A20N", None, Retrofits::default())
        .new_aircraft
        .unwrap();
    // Three months on order, flying from the fourth.
    for _ in 0..3 {
        let report = advance_month(&mut world, data, &[]);
        assert!(!report.events.contains(&TurnEvent::AircraftDelivered { aircraft: id }));
    }
    let report = advance_month(&mut world, data, &[]);
    assert!(report.events.contains(&TurnEvent::AircraftDelivered { aircraft: id }));
    assert_eq!(world.aircraft[id.index()].status, AircraftStatus::Active);
}

#[test]
fn the_747_the_a380_and_concorde_are_on_sale() {
    let data = data();
    for code in ["B744", "B748", "A388", "CONC"] {
        assert!(data.aircraft_type(type_id(code)).in_production, "{code}");
    }
    let mut world = singapore();
    world.airlines[0].cash_cents = 100_000_000_000;
    let bought = apply(
        &mut world,
        data,
        &Command::BuyAircraft {
            airline: PLAYER,
            aircraft_type: type_id("CONC"),
            age_years: 0,
            cabin: None,
            retrofits: Retrofits::default(),
        },
    )
    .unwrap();
    assert!(bought.new_aircraft.is_some());
}

#[test]
fn narrow_bodies_have_no_first_class() {
    let data = data();
    let a20n = data.aircraft_type(type_id("A20N"));
    let mut cabin = preset_layout(
        a20n,
        LayoutPreset::new(LayoutPurpose::Business, RouteClass::Continental),
        &data.rules,
    );
    cabin.rows[0] = 2;
    let mut world = singapore();
    let error = apply(
        &mut world,
        data,
        &Command::LeaseAircraft {
            airline: PLAYER,
            aircraft_type: a20n.id,
            term_turns: 24,
            age_years: 0,
            cabin: Some(cabin),
            retrofits: Retrofits::default(),
        },
    )
    .unwrap_err();
    assert!(matches!(error, CommandError::InvalidCabin(_)));
}

#[test]
fn a_multi_stop_route_serves_every_stop_pair() {
    let data = data();
    let mut world = singapore();
    let a19n = config_of(&world, "A19N");
    let route = open(
        &mut world,
        &["SIN", "KUL", "BKK"],
        vec![RouteAssignment {
            config: a19n,
            weekly_round_trips: 7,
            seasonal: None,
            fare_factor_bp: None,
        }],
    )
    .unwrap();
    // A route sharing the Singapore-Kuala Lumpur segment is allowed.
    open(
        &mut world,
        &["SIN", "KUL", "CGK"],
        vec![RouteAssignment {
            config: a19n,
            weekly_round_trips: 3,
            seasonal: None,
            fare_factor_bp: None,
        }],
    )
    .unwrap();
    // The same stops in the other order are the same route.
    assert!(matches!(
        open(
            &mut world,
            &["BKK", "KUL", "SIN"],
            vec![RouteAssignment {
                config: a19n,
                weekly_round_trips: 1,
                seasonal: None,
                fare_factor_bp: None,
            }],
        ),
        Err(CommandError::DuplicateRoute(_))
    ));

    let report = advance_month(&mut world, data, &[]);
    let r = report.routes.iter().find(|r| r.route == route).unwrap();
    assert_eq!(r.segments.len(), 4);
    // Three markets each way: SIN-KUL, SIN-BKK and KUL-BKK.
    assert_eq!(r.markets.len(), 6);
    assert!(r.passengers() > 0);
    for segment in &r.segments {
        for class in 0..4 {
            assert!(segment.boarded[class] <= segment.seats[class]);
        }
    }
    let detail = query::route_detail(&world, data, PLAYER, route, &[report]).unwrap();
    assert_eq!(detail.markets.len(), 3);
    assert_eq!(detail.row.stop_codes, ["SIN", "KUL", "BKK"]);
}

#[test]
fn a_route_can_mix_configurations_and_concorde() {
    let data = data();
    let mut world = singapore();
    let a19n = config_of(&world, "A19N");
    // Another A19N with a business layout is a configuration of its own, and a Concorde.
    let business = LayoutPreset::new(LayoutPurpose::Business, RouteClass::Continental);
    let dense = lease(&mut world, "A19N", Some(business), Retrofits::default())
        .new_aircraft
        .unwrap();
    let concorde = lease(&mut world, "CONC", None, Retrofits::default())
        .new_aircraft
        .unwrap();
    for _ in 0..data.rules.fleet.new_delivery_turns {
        advance_month(&mut world, data, &[]);
    }
    let dense_config = world.aircraft[dense.index()].config();
    let concorde_config = world.aircraft[concorde.index()].config();
    assert_ne!(dense_config, a19n);

    let configs = query::fleet_configs(&world, data, PLAYER);
    assert_eq!(
        configs
            .iter()
            .filter(|c| c.config.config.aircraft_type == a19n.aircraft_type)
            .count(),
        2
    );

    // Singapore-Hong Kong is beyond the AT76: it is listed, but out of range.
    let market = query::market_info(&world, data, PLAYER, &[airport("SIN"), airport("HKG")]).unwrap();
    let at76 = market
        .configs
        .iter()
        .find(|c| c.config.config.aircraft_type == type_id("AT76"))
        .unwrap();
    assert!(!at76.in_range);
    assert_eq!(at76.spare_round_trips, 0);
    // The new Concorde flies nothing yet, so it has time for the route.
    let concorde_option = market
        .configs
        .iter()
        .find(|c| c.config.config == concorde_config)
        .unwrap();
    assert!(concorde_option.in_range && concorde_option.spare_round_trips > 0);

    let route = open(
        &mut world,
        &["SIN", "HKG"],
        vec![
            RouteAssignment {
                config: a19n,
                weekly_round_trips: 7,
                seasonal: None,
                fare_factor_bp: None,
            },
            RouteAssignment {
                config: dense_config,
                weekly_round_trips: 5,
                seasonal: None,
                fare_factor_bp: None,
            },
            RouteAssignment {
                config: concorde_config,
                weekly_round_trips: 7,
                seasonal: None,
                fare_factor_bp: None,
            },
        ],
    )
    .unwrap();
    // Seven weekly round trips use up part of the Concorde's spare time.
    let detail = query::route_detail(&world, data, PLAYER, route, &[]).unwrap();
    let after = detail
        .config_options
        .iter()
        .find(|c| c.config.config == concorde_config)
        .unwrap();
    assert!(after.spare_round_trips < concorde_option.spare_round_trips);
    // A configuration listed twice is rejected.
    let twice = apply(
        &mut world,
        data,
        &Command::SetRouteFleet {
            route,
            assignments: vec![
                RouteAssignment {
                    config: a19n,
                    weekly_round_trips: 1,
                    seasonal: None,
                    fare_factor_bp: None,
                },
                RouteAssignment {
                    config: a19n,
                    weekly_round_trips: 1,
                    seasonal: None,
                    fare_factor_bp: None,
                },
            ],
        },
    );
    assert_eq!(twice.unwrap_err(), CommandError::DuplicateConfiguration);

    let rows = query::route_list(&world, data, PLAYER, None);
    let row = rows.iter().find(|r| r.id == route).unwrap();
    assert_eq!(row.weekly_round_trips, 19);
    assert_eq!(row.scheduled_round_trips, 19);
    assert!(
        row.assignments
            .iter()
            .all(|a| a.scheduled_round_trips == a.weekly_round_trips)
    );

    let report = advance_month(&mut world, data, &[]);
    assert!(
        report
            .commands
            .iter()
            .all(|c| matches!(c, CommandOutcome::Applied { .. }))
    );
    let r = report.routes.iter().find(|r| r.route == route).unwrap();
    let seats: u32 = r.segments[0].seats.iter().sum();
    let a19n_t = data.aircraft_type(a19n.aircraft_type);
    let concorde_t = data.aircraft_type(concorde_config.aircraft_type);
    let days = report.date.days();
    let expected = departures_in_month(7, days) * total_seats(a19n_t, &a19n.cabin)
        + departures_in_month(5, days) * total_seats(a19n_t, &dense_config.cabin)
        + departures_in_month(7, days) * total_seats(concorde_t, &concorde_config.cabin);
    assert_eq!(seats, expected);

    // Business has seats (the business-layout A19N); setting its fare level
    // alone raises business fares, leaves economy alone and loses no seats.
    let business = CabinClass::Business.index();
    let before = query::route_detail(&world, data, PLAYER, route, &[]).unwrap();
    assert!(before.classes_offered[business]);
    let (_, max) = sim_core::command::fare_level_band(data);
    let mut dear = world.clone();
    apply(
        &mut dear,
        data,
        &Command::SetFareLevels {
            route,
            fare_levels_bp: [10000, max, 10000, 10000],
        },
    )
    .unwrap();
    let after = query::route_detail(&dear, data, PLAYER, route, &[]).unwrap();
    assert!(after.markets[0].premium_fares_cents[business] > before.markets[0].premium_fares_cents[business]);
    assert_eq!(after.markets[0].base_fare_cents, before.markets[0].base_fare_cents);
    // Same seed, same month: only the business fare differs.
    let usual = advance_month(&mut world, data, &[]);
    let pricey = advance_month(&mut dear, data, &[]);
    let boarded = |report: &sim_core::report::TurnReport| {
        report.routes.iter().find(|r| r.route == route).unwrap().segments[0].boarded[business]
    };
    // Business is full either way here, so allow for per-service rounding;
    // the demand split itself is unit-tested in `turn`.
    assert!(
        boarded(&pricey) <= boarded(&usual) + 1,
        "{} > {}",
        boarded(&pricey),
        boarded(&usual)
    );
}

#[test]
fn a_retrofit_applies_from_the_next_turn_without_downtime() {
    let data = data();
    assert_eq!(data.rules.retrofit.downtime_turns, 0);
    let mut world = singapore();
    let at76 = world
        .aircraft
        .iter()
        .find(|a| a.aircraft_type == type_id("AT76"))
        .unwrap()
        .id;
    let cabin = world.aircraft[at76.index()].cabin;
    let wifi = Retrofits {
        wifi: true,
        ..Retrofits::default()
    };
    let report = advance_month(
        &mut world,
        data,
        &[Command::ModifyAircraft {
            aircraft: at76,
            cabin,
            retrofits: wifi,
        }],
    );
    assert!(matches!(report.commands[0], CommandOutcome::Applied { .. }));
    assert!(report.airlines[0].ledger.modification_cents > 0);
    // No hangar time: the aircraft stays in service with its retrofit.
    assert_eq!(world.aircraft[at76.index()].status, AircraftStatus::Active);
    assert!(world.aircraft[at76.index()].retrofits.wifi);
    assert_eq!(
        apply(
            &mut world,
            data,
            &Command::ModifyAircraft {
                aircraft: at76,
                cabin,
                retrofits: Retrofits::default(),
            },
        )
        .unwrap_err(),
        CommandError::RetrofitRemoved
    );
}

#[test]
fn modifying_a_configuration_changes_every_aircraft_and_its_routes() {
    let data = data();
    let mut world = singapore();
    let a19n = config_of(&world, "A19N");
    // The leased start has two of them.
    let count = world.aircraft.iter().filter(|a| a.config() == a19n).count();
    assert_eq!(count, 2);
    let route = open(
        &mut world,
        &["SIN", "KUL"],
        vec![RouteAssignment {
            config: a19n,
            weekly_round_trips: 7,
            seasonal: None,
            fare_factor_bp: None,
        }],
    )
    .unwrap();
    let wifi = Retrofits {
        wifi: true,
        ..a19n.retrofits
    };
    apply(
        &mut world,
        data,
        &Command::ModifyConfiguration {
            airline: PLAYER,
            config: a19n,
            cabin: a19n.cabin,
            retrofits: wifi,
        },
    )
    .unwrap();
    let modified = AircraftConfig {
        retrofits: wifi,
        ..a19n
    };
    assert!(world.aircraft.iter().all(|a| a.config() != a19n));
    assert_eq!(world.aircraft.iter().filter(|a| a.config() == modified).count(), count);
    // The route now flies the new configuration, same frequency.
    assert_eq!(
        world.routes[route.index()].assignments,
        vec![RouteAssignment {
            config: modified,
            weekly_round_trips: 7,
            seasonal: None,
            fare_factor_bp: None,
        }]
    );
    let summary = query::fleet_configs(&world, data, PLAYER);
    let row = summary.iter().find(|c| c.config.config == modified).unwrap();
    assert_eq!(row.modifiable, count as u32);
    // Nothing left of the old configuration to modify.
    assert_eq!(
        apply(
            &mut world,
            data,
            &Command::ModifyConfiguration {
                airline: PLAYER,
                config: a19n,
                cabin: a19n.cabin,
                retrofits: wifi,
            },
        )
        .unwrap_err(),
        CommandError::NoAircraftToModify
    );
}
