//! Founding AI airlines at the start of a game.
//!
//! Runs once, after the scenario built the player's airline and before the
//! first turn. Each AI airline draws a profile, a hub, a fictional name, a
//! starting fleet and a starting network sized to demand. Its routes are
//! opened through [`Command::OpenRoute`], so they obey the same rules as the
//! player's.

use std::collections::BTreeSet;

use rand_chacha::ChaCha8Rng;
use sim_core::cabin::{AircraftConfig, Retrofits, preset_layout, suggested_preset};
use sim_core::command::{Command, apply};
use sim_core::finance::{book_value_at_age_cents, lease_rent_at_age_cents};
use sim_core::game_data::GameData;
use sim_core::hub_schedule::HubSchedule;
use sim_core::ids::{AircraftId, AirlineId, AirportId, CityId};
use sim_core::maintenance::initial_check_turns;
use sim_core::rng::{Stage, below, stage_rng, unit_f64};
use sim_core::schedule::RotationMode;
use sim_core::world::{Aircraft, AircraftStatus, Airline, HubTiming, Ownership, RouteAssignment, World};

use crate::network::{RoutePlan, destinations, size_route};
use crate::profile::{AiConfig, AiProfile};

/// Most AI airlines a game can have.
pub const MAX_AI_AIRLINES: u8 = 20;

/// Destinations tried per airline when building its starting network.
const STARTING_CANDIDATES: usize = 150;

/// Spare aircraft added to each configuration's need, as a share of it
/// (at least half an aircraft, before rounding up).
const SPARE_SHARE: f64 = 0.08;

/// Hubs tried per airline before it is left out.
const HUB_TRIES: usize = 30;

/// Fewest routes a starting network needs for its hub to be chosen; it
/// also needs half the profile's smallest fleet.
const MIN_STARTING_ROUTES: usize = 3;

/// Adds AI airlines to a freshly built world.
///
/// # Arguments
/// * `world` - The starting world with the player's airline; AI airlines
///   get the next airline IDs.
/// * `data` - Static game data.
/// * `config` - AI profiles and name lists.
/// * `count` - Number of AI airlines, capped at [`MAX_AI_AIRLINES`].
///
/// # Returns
/// The IDs of the airlines founded. Fewer than `count` when the world runs
/// out of hub cities.
///
/// # Determinism
/// Draws from the world-setup stream of the world's seed.
pub fn found_rivals(world: &mut World, data: &GameData, config: &AiConfig, count: u8) -> Vec<AirlineId> {
    let mut rng = stage_rng(world.seed, 0, 0, Stage::WorldSetup);
    let mut used_cities: BTreeSet<CityId> = world
        .airlines
        .iter()
        .filter_map(|a| data.airport_city[a.home_base.index()])
        .collect();
    let mut used_names: BTreeSet<String> = world.airlines.iter().map(|a| a.name.clone()).collect();
    let mut founded = Vec::new();
    for _ in 0..count.min(MAX_AI_AIRLINES) {
        let Some((key, profile)) = pick_profile(config, &mut rng) else {
            break;
        };
        // A hub must have enough markets for a network; a few tries find one.
        let mut chosen = None;
        for _ in 0..HUB_TRIES {
            let Some(hub) = pick_hub(data, profile, &used_cities, &mut rng) else {
                break;
            };
            if let Some(city) = data.airport_city[hub.index()] {
                used_cities.insert(city);
            }
            let size = between(&mut rng, profile.fleet_size[0], profile.fleet_size[1]);
            let network = plan_network(world, data, hub, profile, size);
            let aircraft: f64 = network.iter().map(|r| r.plan.aircraft_needed).sum();
            let fewest = f64::from(profile.fleet_size[0]) / 2.0;
            if network.len() >= MIN_STARTING_ROUTES && aircraft >= fewest {
                chosen = Some((hub, network));
                break;
            }
        }
        let Some((hub, network)) = chosen else {
            continue;
        };
        let name = pick_name(config, &used_names, &mut rng);
        used_names.insert(name.clone());
        let id = found_airline(world, data, key, profile, hub, name, &network, &mut rng);
        open_network(world, data, id, hub, profile, &network);
        founded.push(id);
    }
    founded
}

fn pick_profile<'a>(config: &'a AiConfig, rng: &mut ChaCha8Rng) -> Option<(&'a str, &'a AiProfile)> {
    let total: u64 = config.profiles.values().map(|p| u64::from(p.weight)).sum();
    let mut ticket = below(rng, total);
    for (key, profile) in &config.profiles {
        let weight = u64::from(profile.weight);
        if ticket < weight {
            return Some((key.as_str(), profile));
        }
        ticket -= weight;
    }
    None
}

/// A hub in the profile's rank range in a city no airline is based in;
/// any free city when the range has none left.
fn pick_hub(data: &GameData, p: &AiProfile, used: &BTreeSet<CityId>, rng: &mut ChaCha8Rng) -> Option<AirportId> {
    let free = |a: &&sim_core::airport::Airport| data.airport_city[a.id.index()].is_some_and(|c| !used.contains(&c));
    let rank = |a: &sim_core::airport::Airport| data.airport_importance[a.id.index()].rank;
    let mut candidates: Vec<AirportId> = data
        .airports
        .iter()
        .filter(free)
        .filter(|a| (p.hub_rank[0]..=p.hub_rank[1]).contains(&rank(a)))
        .map(|a| a.id)
        .collect();
    if candidates.is_empty() {
        candidates = data
            .airports
            .iter()
            .filter(free)
            .filter(|a| rank(a) <= p.destination_rank_max)
            .map(|a| a.id)
            .collect();
    }
    if candidates.is_empty() {
        return None;
    }
    Some(candidates[below(rng, candidates.len() as u64) as usize])
}

/// A name no airline has: a word no other airline's name starts with and
/// a suffix, numbered if every combination tried is taken.
fn pick_name(config: &AiConfig, used: &BTreeSet<String>, rng: &mut ChaCha8Rng) -> String {
    let words = &config.names.words;
    let suffixes = &config.names.suffixes;
    let is_free = |word: &str| !used.iter().any(|n| n.split(' ').next() == Some(word));
    let mut name = String::new();
    for _ in 0..64 {
        let word = &words[below(rng, words.len() as u64) as usize];
        let suffix = &suffixes[below(rng, suffixes.len() as u64) as usize];
        name = format!("{word} {suffix}");
        if is_free(word) {
            return name;
        }
    }
    (2..)
        .map(|n| format!("{name} {n}"))
        .find(|n| !used.contains(n))
        .unwrap_or(name)
}

/// A draw in `[low, high]`.
fn between(rng: &mut ChaCha8Rng, low: u32, high: u32) -> u32 {
    low + below(rng, u64::from(high - low) + 1) as u32
}

/// Creates the airline and the fleet its starting network needs, plus
/// spares; returns its ID.
#[allow(clippy::too_many_arguments)] // One call site; a struct would only rename them.
fn found_airline(
    world: &mut World,
    data: &GameData,
    key: &str,
    p: &AiProfile,
    hub: AirportId,
    name: String,
    network: &[PlannedRoute],
    rng: &mut ChaCha8Rng,
) -> AirlineId {
    let rules = &data.rules;
    let id = AirlineId(world.airlines.len() as u32);
    let mut needs: Vec<(AircraftConfig, f64)> = Vec::new();
    for route in network {
        match needs.iter_mut().find(|(c, _)| *c == route.plan.config) {
            Some((_, n)) => *n += route.plan.aircraft_needed,
            None => needs.push((route.plan.config, route.plan.aircraft_needed)),
        }
    }
    let counts: Vec<(AircraftConfig, u32)> = needs
        .into_iter()
        .map(|(c, n)| (c, libm::ceil(n + (n * SPARE_SHARE).max(0.5)) as u32))
        .collect();
    let size: u32 = counts.iter().map(|(_, n)| n).sum();
    let defaults = p.service_defaults;
    let score = rules.service.builtin_effect(defaults.continental).score;
    world.airlines.push(Airline {
        id,
        name,
        home_base: hub,
        is_player: false,
        cash_cents: p.cash_per_aircraft_cents * i64::from(size),
        debt_cents: p.debt_per_aircraft_cents * i64::from(size),
        service_defaults: defaults,
        service_penalty: 0,
        turnaround_buffer_minutes: 0,
        service_score: score,
        brand_score: score,
        service_history: vec![score],
        negative_cash_turns: 0,
        bankrupt: false,
        ai_profile: Some(key.to_string()),
        sale: None,
        dissolved: false,
        hubs: Vec::new(),
        hub_schedules: if p.hub_schedule != HubSchedule::Rolling {
            vec![HubTiming {
                airport: hub,
                schedule: p.hub_schedule,
            }]
        } else {
            Vec::new()
        },
        service_presets: Vec::new(),
        vps: Vec::new(),
        properties: Vec::new(),
        naming_rights: Vec::new(),
        awareness: Vec::new(),
    });
    let turn = world.date.turn_index();
    for (config, count) in counts {
        let t = data.aircraft_type(config.aircraft_type);
        for n in 0..count {
            let age_months = between(rng, p.age_months[0], p.age_months[1]);
            let ownership = if unit_f64(rng) < p.leased_share {
                Ownership::DryLease {
                    rent_cents_per_month: lease_rent_at_age_cents(t, age_months, rules),
                    lease_end_turn: turn + between(rng, 12, 72),
                }
            } else {
                Ownership::Owned {
                    book_value_cents: book_value_at_age_cents(t, age_months, rules),
                }
            };
            let (next_c_check_turn, next_d_check_turn) =
                initial_check_turns(age_months, (n, count), turn, &rules.maintenance);
            world.aircraft.push(Aircraft {
                id: AircraftId(world.aircraft.len() as u32),
                airline: id,
                aircraft_type: config.aircraft_type,
                cabin: config.cabin,
                retrofits: config.retrofits,
                ownership,
                age_months,
                status: AircraftStatus::Active,
                rotation_mode: RotationMode::Auto,
                rotation: Vec::new(),
                next_c_check_turn,
                next_d_check_turn,
            });
        }
    }
    id
}

/// Aircraft of each configuration of an airline, in configuration order.
pub fn fleet_by_config(world: &World, airline: AirlineId) -> Vec<(AircraftConfig, f64)> {
    let mut configs: Vec<(AircraftConfig, f64)> = Vec::new();
    for a in world
        .aircraft
        .iter()
        .filter(|a| a.airline == airline && a.is_in_fleet())
    {
        match configs.iter_mut().find(|(c, _)| *c == a.config()) {
            Some((_, n)) => *n += 1.0,
            None => configs.push((a.config(), 1.0)),
        }
    }
    configs
}

/// A route of a starting network.
#[derive(Debug, Clone, Copy)]
struct PlannedRoute {
    destination: AirportId,
    plan: RoutePlan,
}

/// The configurations a profile flies: each fleet type in the layout its
/// service defaults suggest.
fn profile_configs(data: &GameData, p: &AiProfile) -> Vec<AircraftConfig> {
    let rules = &data.rules;
    p.fleet
        .iter()
        .filter_map(|f| data.aircraft_type_id(&f.aircraft_type))
        .map(|id| {
            let t = data.aircraft_type(id);
            AircraftConfig {
                aircraft_type: id,
                cabin: preset_layout(t, suggested_preset(t, &p.service_defaults, rules), rules),
                retrofits: Retrofits::default(),
            }
        })
        .collect()
}

/// Plans a starting network from `hub`: the busiest markets first, each
/// sized to demand, until the routes need `size` aircraft less spares. Each
/// type may take up to `size` times its fleet share, rounded up.
fn plan_network(world: &World, data: &GameData, hub: AirportId, p: &AiProfile, size: u32) -> Vec<PlannedRoute> {
    let target = f64::from(size) / (1.0 + SPARE_SHARE);
    let mut free: Vec<(AircraftConfig, f64)> = profile_configs(data, p)
        .into_iter()
        .zip(&p.fleet)
        .map(|(c, f)| (c, libm::ceil(target * f.share)))
        .collect();
    // Nobody flies from the new hub yet; any airline ID gives the same list.
    let candidates = destinations(world, data, AirlineId(u32::MAX), hub, p);
    let mut used = 0.0;
    let mut network = Vec::new();
    for destination in candidates.iter().take(STARTING_CANDIDATES) {
        if used >= target {
            break;
        }
        let Some(plan) = size_route(data, destination, &free, p) else {
            continue;
        };
        if let Some((_, n)) = free.iter_mut().find(|(c, _)| *c == plan.config) {
            *n -= plan.aircraft_needed;
        }
        used += plan.aircraft_needed;
        network.push(PlannedRoute {
            destination: destination.airport,
            plan,
        });
    }
    network
}

/// Opens the planned starting network. A route the rules refuse is left out.
fn open_network(
    world: &mut World,
    data: &GameData,
    airline: AirlineId,
    hub: AirportId,
    p: &AiProfile,
    network: &[PlannedRoute],
) {
    for route in network {
        let command = Command::OpenRoute {
            airline,
            stops: vec![hub, route.destination],
            assignments: vec![RouteAssignment {
                config: route.plan.config,
                weekly_round_trips: route.plan.weekly_round_trips,
                seasonal: None,
                fare_factor_bp: None,
            }],
            fare_levels_bp: Some([p.fare_level_bp; 4]),
            service_preset: None,
        };
        // Launch charges are not booked: the network exists before the game starts.
        if let Ok(applied) = apply(world, data, &command)
            && let Some(id) = applied.new_route
        {
            world.routes[id.index()].established = true;
        }
    }
}
