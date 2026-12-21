//! Itemised service presets on the `us_east_hubs` scenario: editing the
//! built-in presets, making, using and deleting the airline's own, and how
//! a preset changes a route's service score, cost and extra revenue.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use sim_core::command::{Command, CommandError, apply};
use sim_core::game_data::{DataSources, GameData};
use sim_core::ids::{RouteId, ServicePresetId};
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::service::service_overview;
use sim_core::turn::advance_month;
use sim_core::world::{RouteClass, World};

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

fn levels(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(i, l)| (i.to_string(), l.to_string())).collect()
}

fn save(
    world: &mut World,
    data: &GameData,
    preset: Option<ServicePresetId>,
    name: &str,
    pairs: &[(&str, &str)],
) -> Result<(), CommandError> {
    apply(
        world,
        data,
        &Command::SaveServicePreset {
            airline: PLAYER,
            preset,
            name: name.into(),
            levels: levels(pairs),
        },
    )
    .map(|_| ())
}

fn first_route(world: &World) -> RouteId {
    world.open_routes(PLAYER).next().unwrap().id
}

#[test]
fn a_new_preset_can_be_flown_and_deleted_once_unused() {
    let (data, mut world) = start();
    save(
        &mut world,
        &data,
        None,
        "  Red-eye  ",
        &[("catering", "snack"), ("wifi", "free")],
    )
    .unwrap();
    let id = ServicePresetId::FIRST_CUSTOM;
    let own = world.airlines[PLAYER.index()].own_service_preset(id).unwrap();
    assert_eq!(own.name, "Red-eye", "the name is trimmed");

    let route = first_route(&world);
    apply(&mut world, &data, &Command::SetRouteService { route, preset: id }).unwrap();
    let in_use = apply(
        &mut world,
        &data,
        &Command::DeleteServicePreset {
            airline: PLAYER,
            preset: id,
        },
    );
    assert_eq!(in_use.err(), Some(CommandError::ServicePresetInUse { routes: 1 }));

    apply(
        &mut world,
        &data,
        &Command::SetRouteService {
            route,
            preset: ServicePresetId::STANDARD,
        },
    )
    .unwrap();
    apply(
        &mut world,
        &data,
        &Command::DeleteServicePreset {
            airline: PLAYER,
            preset: id,
        },
    )
    .unwrap();
    assert!(!world.airlines[PLAYER.index()].has_service_preset(id));
    let unknown = apply(&mut world, &data, &Command::SetRouteService { route, preset: id });
    assert_eq!(unknown.err(), Some(CommandError::UnknownServicePreset(id)));
}

#[test]
fn bad_presets_are_rejected() {
    let (data, mut world) = start();
    let unknown_item = save(&mut world, &data, None, "X", &[("spa", "yes")]);
    assert_eq!(
        unknown_item.err(),
        Some(CommandError::UnknownServiceLevel("spa".into()))
    );
    let unknown_level = save(&mut world, &data, None, "X", &[("catering", "caviar")]);
    assert_eq!(
        unknown_level.err(),
        Some(CommandError::UnknownServiceLevel("catering.caviar".into()))
    );
    let max = data.rules.service.max_name_chars;
    let empty = save(&mut world, &data, None, "   ", &[]);
    assert_eq!(empty.err(), Some(CommandError::BadPresetName { max }));
    let long = "x".repeat(usize::from(max) + 1);
    assert_eq!(
        save(&mut world, &data, None, &long, &[]).err(),
        Some(CommandError::BadPresetName { max })
    );

    let most = data.rules.service.max_presets;
    for n in 3..most {
        save(&mut world, &data, None, &format!("P{n}"), &[]).unwrap();
    }
    assert_eq!(
        save(&mut world, &data, None, "One more", &[]).err(),
        Some(CommandError::TooManyServicePresets { max: most })
    );
    let default = apply(
        &mut world,
        &data,
        &Command::SetServiceDefault {
            airline: PLAYER,
            route_class: RouteClass::Regional,
            preset: ServicePresetId(99),
        },
    );
    assert_eq!(
        default.err(),
        Some(CommandError::UnknownServicePreset(ServicePresetId(99)))
    );
}

#[test]
fn editing_a_builtin_preset_changes_its_routes_and_can_be_reset() {
    let (data, mut world) = start();
    let rules = &data.rules.service;
    let before = service_overview(&world, rules, PLAYER).unwrap();
    let standard = |o: &sim_core::service::ServiceOverview| {
        o.presets
            .iter()
            .find(|p| p.id == ServicePresetId::STANDARD)
            .unwrap()
            .clone()
    };
    let old = standard(&before);
    assert!(!old.is_edited && old.routes > 0);
    assert_eq!(old.effect, rules.builtin_effect(ServicePresetId::STANDARD));
    assert_eq!(old.levels.len(), rules.items.len(), "every item is spelled out");

    // Free seat selection on top of the standard product.
    let mut richer: Vec<(&str, &str)> = old.levels.iter().map(|(i, l)| (i.as_str(), l.as_str())).collect();
    richer.retain(|(i, _)| *i != "seat_selection");
    richer.push(("seat_selection", "free"));
    save(&mut world, &data, Some(ServicePresetId::STANDARD), "ignored", &richer).unwrap();
    let edited = standard(&service_overview(&world, rules, PLAYER).unwrap());
    assert!(edited.is_edited);
    assert_eq!(edited.name, "", "built-in presets keep their translated name");
    assert!(edited.effect.score > old.effect.score);
    assert!(edited.effect.ancillary_cents_per_passenger < old.effect.ancillary_cents_per_passenger);
    let airline = &world.airlines[PLAYER.index()];
    assert_eq!(airline.service_effect(ServicePresetId::STANDARD, rules), edited.effect);

    apply(
        &mut world,
        &data,
        &Command::DeleteServicePreset {
            airline: PLAYER,
            preset: ServicePresetId::STANDARD,
        },
    )
    .unwrap();
    let reset = standard(&service_overview(&world, rules, PLAYER).unwrap());
    assert!(!reset.is_edited);
    assert_eq!(reset.effect, old.effect);
}

#[test]
fn a_richer_preset_raises_the_service_score_and_cost() {
    let run = |richer: bool| {
        let (data, mut world) = start();
        if richer {
            let all_top: Vec<(String, String)> = data
                .rules
                .service
                .items
                .iter()
                .map(|i| (i.key.clone(), i.levels.last().unwrap().key.clone()))
                .collect();
            let pairs: Vec<(&str, &str)> = all_top.iter().map(|(i, l)| (i.as_str(), l.as_str())).collect();
            save(&mut world, &data, Some(ServicePresetId::STANDARD), "", &pairs).unwrap();
        }
        let report = advance_month(&mut world, &data, &[]);
        let a = &report.airlines[PLAYER.index()];
        (world.airlines[PLAYER.index()].service_score, a.ledger.service_cents)
    };
    let (plain_score, plain_cost) = run(false);
    let (rich_score, rich_cost) = run(true);
    assert!(rich_score > plain_score, "{rich_score} vs {plain_score}");
    assert!(rich_cost > plain_cost, "{rich_cost} vs {plain_cost}");
}

#[test]
fn old_preset_names_still_load() {
    let id: ServicePresetId = serde_json::from_str(r#""low_cost""#).unwrap();
    assert_eq!(id, ServicePresetId::LOW_COST);
}
