//! Random events: severe weather, strikes, volcanic ash, epidemics and
//! fuel price shocks (turn stage 3, after the economy).
//!
//! Each month [`step_events`] drops the events that are over, fades the
//! demand cut of epidemics, and draws new events from the `Events` random
//! stream, so the economy and every other stage draw the same numbers
//! whether events are on or off. What an event does:
//!
//! * Weather, strikes and volcanic ash close airports for a few days of the
//!   month: each leg touching such an airport on those days is cancelled
//!   with the event's chance in stage 8 ([`Disruptions`]). Passengers get
//!   care and rebooking but no compensation, and the cancellation does not
//!   count against the airline's reputation.
//! * Epidemics cut travel demand in one region (or the whole world for a
//!   pandemic) and fade month by month (see [`travel_factors`]).
//! * A fuel shock lifts the fuel price index at once; the economy's mean
//!   reversion brings it back.
//!
//! Events happen only where airlines fly: weather and strikes pick from the
//! airports of open routes. The sandbox setting [`EventFrequency`] scales
//! every chance, and `Off` stops new events. All chances and sizes are
//! design assumptions in `rules.toml` `[events]`.

use std::collections::{BTreeMap, BTreeSet};

use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::calendar::GameDate;
use crate::game_data::GameData;
use crate::geo::{LatLon, great_circle_km};
use crate::ids::{AirportId, RegionId};
use crate::rng::{below, unit_f64};
use crate::rules::{DisruptionRules, EventRules};
use crate::world::World;

use crate::schedule::MINUTES_PER_DAY;

/// How often random events happen, a sandbox setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum EventFrequency {
    /// No new events.
    Off,
    /// Half the usual chances.
    Rare,
    /// The usual chances.
    #[default]
    Normal,
    /// Twice the usual chances.
    Frequent,
}

impl EventFrequency {
    /// Multiplier on every event chance for this setting.
    pub fn scale(self, rules: &EventRules) -> f64 {
        match self {
            EventFrequency::Off => 0.0,
            EventFrequency::Rare => rules.frequency_scale[0],
            EventFrequency::Normal => rules.frequency_scale[1],
            EventFrequency::Frequent => rules.frequency_scale[2],
        }
    }
}

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// Storms, snow or a typhoon at one airport.
    Weather,
    /// Air traffic control or airport staff strike in one country.
    Strike,
    /// An eruption's ash cloud closes airspace around a volcano.
    VolcanicAsh,
    /// An epidemic cuts travel to and from one region.
    Epidemic,
    /// A pandemic cuts travel worldwide.
    Pandemic,
    /// The fuel price jumps.
    FuelShock,
}

/// Where an event applies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EventScope {
    /// One airport.
    Airport {
        /// The airport.
        airport: AirportId,
    },
    /// Every airport of one country.
    Country {
        /// ISO 3166-1 alpha-2 code.
        iso_country: String,
    },
    /// Every airport within a radius of an erupting volcano.
    Volcano {
        /// Index of the volcano in `rules.toml` `[[events.volcanoes]]`.
        volcano: u32,
        /// Its name.
        name: String,
        /// Radius. Unit: km.
        radius_km: u32,
    },
    /// Every city of one economic region.
    Region {
        /// The region.
        region: RegionId,
        /// Its key in `rules.toml` `[[economy.regions]]`.
        key: String,
    },
    /// The whole world.
    World,
}

/// Airports closed for some days of the month.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Disruption {
    /// First day, counted from 1.
    pub first_day: u8,
    /// Number of days, ending at the end of the month at the latest.
    pub days: u8,
    /// Chance that each leg touching the area on those days is cancelled.
    /// Unit: basis points.
    pub cancel_bp: u16,
}

/// An event in progress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct WorldEvent {
    /// What happened.
    pub kind: EventKind,
    /// Where.
    pub scope: EventScope,
    /// The month it started.
    pub started: GameDate,
    /// Closed days this month, for weather, strikes and ash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub disruption: Option<Disruption>,
    /// Share of travel demand cut this month, for epidemics. Unit: basis points.
    #[serde(default)]
    pub demand_cut_bp: u16,
    /// Rise of the fuel index when it started, for fuel shocks. Unit: basis
    /// points of the index.
    #[serde(default)]
    pub fuel_rise_bp: u16,
}

/// Ends finished events, fades epidemics and starts new events for the
/// world's current month.
///
/// # Returns
/// The events that started this month, in the order they were drawn.
///
/// # Determinism
/// Draws only from `rng`, the `Events` stream; airports and countries are
/// visited in ID and code order.
pub fn step_events(world: &mut World, data: &GameData, rng: &mut ChaCha8Rng) -> Vec<WorldEvent> {
    let rules = &data.rules.events;
    let date = world.date;
    // Disruptions last one month; epidemics fade until they are small.
    world.events.retain_mut(|e| match e.kind {
        EventKind::Epidemic | EventKind::Pandemic => {
            let recovery = if e.kind == EventKind::Pandemic {
                rules.pandemic.recovery
            } else {
                rules.epidemic.recovery
            };
            let cut = (f64::from(e.demand_cut_bp) * (1.0 - recovery)).round() as u16;
            e.demand_cut_bp = cut;
            cut >= rules.epidemic_end_below_bp
        }
        _ => false,
    });
    let scale = world.settings.random_events.scale(rules);
    if scale <= 0.0 {
        return Vec::new();
    }
    let days = date.days();
    let mut started = Vec::new();
    let served = served_airports(world);
    // Severe weather, airport by airport, more often in the storm season.
    for &airport in &served {
        let a = data.airport(airport);
        let chance = rules.weather.chance * scale * storm_season(a.position, date, rules);
        if unit_f64(rng) < chance {
            started.push(WorldEvent {
                kind: EventKind::Weather,
                scope: EventScope::Airport { airport },
                started: date,
                disruption: Some(draw_disruption(&rules.weather, days, rng)),
                demand_cut_bp: 0,
                fuel_rise_bp: 0,
            });
        }
    }
    // Strikes, country by country.
    let countries: BTreeSet<&str> = served.iter().map(|&a| data.airport(a).iso_country.as_str()).collect();
    for country in countries {
        if unit_f64(rng) < rules.strike.chance * scale {
            started.push(WorldEvent {
                kind: EventKind::Strike,
                scope: EventScope::Country {
                    iso_country: country.to_string(),
                },
                started: date,
                disruption: Some(draw_disruption(&rules.strike, days, rng)),
                demand_cut_bp: 0,
                fuel_rise_bp: 0,
            });
        }
    }
    // An eruption somewhere.
    if !rules.volcanoes.is_empty() && unit_f64(rng) < rules.ash.chance * scale {
        let volcano = below(rng, rules.volcanoes.len() as u64) as u32;
        let [low, high] = rules.ash_radius_km;
        let radius_km = low + below(rng, u64::from(high - low) + 1) as u32;
        started.push(WorldEvent {
            kind: EventKind::VolcanicAsh,
            scope: EventScope::Volcano {
                volcano,
                name: rules.volcanoes[volcano as usize].name.clone(),
                radius_km,
            },
            started: date,
            disruption: Some(draw_disruption(&rules.ash, days, rng)),
            demand_cut_bp: 0,
            fuel_rise_bp: 0,
        });
    }
    // Epidemics: at most one in progress anywhere.
    let epidemic_running = world
        .events
        .iter()
        .any(|e| matches!(e.kind, EventKind::Epidemic | EventKind::Pandemic));
    if !epidemic_running {
        let roll = unit_f64(rng);
        let regions = data.rules.economy.regions.len() as u64;
        if roll < rules.pandemic.chance * scale {
            started.push(WorldEvent {
                kind: EventKind::Pandemic,
                scope: EventScope::World,
                started: date,
                disruption: None,
                demand_cut_bp: draw_bp(rules.pandemic.depth, rng),
                fuel_rise_bp: 0,
            });
        } else if regions > 0 && roll < (rules.pandemic.chance + rules.epidemic.chance) * scale {
            let region = RegionId(below(rng, regions) as u32);
            started.push(WorldEvent {
                kind: EventKind::Epidemic,
                scope: EventScope::Region {
                    region,
                    key: data.rules.economy.regions[region.index()].key.clone(),
                },
                started: date,
                disruption: None,
                demand_cut_bp: draw_bp(rules.epidemic.depth, rng),
                fuel_rise_bp: 0,
            });
        }
    }
    // A fuel price shock.
    if unit_f64(rng) < rules.fuel_shock_chance * scale {
        let rise_bp = draw_bp(rules.fuel_shock_rise, rng);
        let economy = &mut world.economy;
        let before = economy.fuel_index;
        economy.fuel_index = (economy.fuel_index + f64::from(rise_bp) / 10_000.0).min(data.rules.economy.index_ceiling);
        started.push(WorldEvent {
            kind: EventKind::FuelShock,
            scope: EventScope::World,
            started: date,
            disruption: None,
            demand_cut_bp: 0,
            fuel_rise_bp: ((economy.fuel_index - before) * 10_000.0).round() as u16,
        });
    }
    world.events.extend(started.iter().cloned());
    started
}

/// Airports of every open route of an airline still flying, in ID order.
fn served_airports(world: &World) -> BTreeSet<AirportId> {
    world
        .routes
        .iter()
        .filter(|r| r.is_open && world.airlines.get(r.airline.index()).is_some_and(|a| !a.bankrupt))
        .flat_map(|r| r.stops.iter().copied())
        .collect()
}

/// Multiplier of the weather chance in an airport's storm season: winter
/// storms away from the tropics, typhoons and hurricanes within them.
fn storm_season(position: LatLon, date: GameDate, rules: &EventRules) -> f64 {
    let lat = position.lat_deg;
    let month = date.month;
    // Months counted in the airport's own hemisphere: southern ones are six
    // months apart.
    let local = if lat >= 0.0 { month } else { (month + 5) % 12 + 1 };
    let in_season = if lat.abs() >= rules.weather_winter_min_lat_deg {
        matches!(local, 12 | 1 | 2)
    } else if lat.abs() <= rules.weather_tropics_max_lat_deg {
        matches!(local, 8..=10)
    } else {
        false
    };
    if in_season {
        rules.weather_season_multiplier
    } else {
        1.0
    }
}

/// Draws a disruption's days and cancellation chance within the month.
fn draw_disruption(rules: &DisruptionRules, days_in_month: u32, rng: &mut ChaCha8Rng) -> Disruption {
    let first_day = 1 + below(rng, u64::from(days_in_month)) as u32;
    let [low, high] = rules.days;
    let length = u32::from(low) + below(rng, u64::from(high - low) + 1) as u32;
    let length = length.min(days_in_month + 1 - first_day);
    Disruption {
        first_day: first_day as u8,
        days: length as u8,
        cancel_bp: draw_bp(rules.cancel_share, rng),
    }
}

/// A share drawn evenly from `[low, high]`, in basis points.
fn draw_bp(range: [f64; 2], rng: &mut ChaCha8Rng) -> u16 {
    let [low, high] = range;
    ((low + (high - low) * unit_f64(rng)) * 10_000.0).round() as u16
}

/// Where and when the month's events close airports, for stage 8.
#[derive(Debug, Clone, Default)]
pub struct Disruptions {
    /// By airport: closed windows as (start minute, end minute, cancel chance).
    windows: BTreeMap<AirportId, Vec<(i32, i32, f64)>>,
}

impl Disruptions {
    /// Collects the closed windows of the world's events.
    pub fn of(world: &World, data: &GameData) -> Disruptions {
        let mut windows: BTreeMap<AirportId, Vec<(i32, i32, f64)>> = BTreeMap::new();
        for event in &world.events {
            let Some(d) = event.disruption else {
                continue;
            };
            let start = (i32::from(d.first_day) - 1) * MINUTES_PER_DAY;
            let window = (
                start,
                start + i32::from(d.days) * MINUTES_PER_DAY,
                f64::from(d.cancel_bp) / 10_000.0,
            );
            for airport in affected_airports(&event.scope, data) {
                windows.entry(airport).or_default().push(window);
            }
        }
        Disruptions { windows }
    }

    /// Whether nothing is closed this month.
    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    /// The chance that a leg between two airports departing at `minute` of
    /// the month is cancelled by an event: the worst closure at either end.
    pub fn cancel_chance(&self, from: AirportId, to: AirportId, minute: i32) -> f64 {
        [from, to]
            .iter()
            .filter_map(|a| self.windows.get(a))
            .flatten()
            .filter(|(start, end, _)| (*start..*end).contains(&minute))
            .map(|(_, _, chance)| *chance)
            .fold(0.0, f64::max)
    }
}

/// The airports an event's scope covers, in ID order; empty for scopes that
/// close no airports.
pub fn affected_airports(scope: &EventScope, data: &GameData) -> Vec<AirportId> {
    match scope {
        EventScope::Airport { airport } => vec![*airport],
        EventScope::Country { iso_country } => data
            .airports
            .iter()
            .filter(|a| &a.iso_country == iso_country)
            .map(|a| a.id)
            .collect(),
        EventScope::Volcano { volcano, radius_km, .. } => {
            let Some(v) = data.rules.events.volcanoes.get(*volcano as usize) else {
                return Vec::new();
            };
            let center = LatLon {
                lat_deg: v.lat_deg,
                lon_deg: v.lon_deg,
            };
            data.airports
                .iter()
                .filter(|a| great_circle_km(center, a.position) <= f64::from(*radius_km))
                .map(|a| a.id)
                .collect()
        }
        EventScope::Region { .. } | EventScope::World => Vec::new(),
    }
}

/// Whether an airline should hear of an event: closures that reach an
/// airport its open routes serve, and every epidemic and fuel shock.
pub fn concerns(event: &WorldEvent, world: &World, data: &GameData, airline: crate::ids::AirlineId) -> bool {
    if event.disruption.is_none() {
        return true;
    }
    let served: BTreeSet<AirportId> = world
        .open_routes(airline)
        .flat_map(|r| r.stops.iter().copied())
        .collect();
    affected_airports(&event.scope, data).iter().any(|a| served.contains(a))
}

/// Travel demand multiplier of each region this month (1.0 = no epidemic),
/// indexed by [`RegionId`], and the multiplier of cities in no region.
pub fn travel_factors(world: &World, data: &GameData) -> (Vec<f64>, f64) {
    let regions = data.rules.economy.regions.len();
    let mut factors = vec![1.0; regions];
    let mut world_factor = 1.0;
    for event in &world.events {
        let keep = 1.0 - f64::from(event.demand_cut_bp) / 10_000.0;
        match event.scope {
            EventScope::World if event.demand_cut_bp > 0 => {
                world_factor *= keep;
                factors.iter_mut().for_each(|f| *f *= keep);
            }
            EventScope::Region { region, .. } => {
                if let Some(f) = factors.get_mut(region.index()) {
                    *f *= keep;
                }
            }
            _ => {}
        }
    }
    (factors, world_factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn southern_storm_season_is_six_months_apart() {
        let rules = crate::rules::Rules::from_toml(include_str!("../../../data/rules.toml"))
            .map(|r| r.events)
            .unwrap_or_else(|e| panic!("{e}"));
        let july = GameDate { year: 1, month: 7 };
        let january = GameDate { year: 1, month: 1 };
        let oslo = LatLon {
            lat_deg: 60.0,
            lon_deg: 10.0,
        };
        let auckland = LatLon {
            lat_deg: -37.0,
            lon_deg: 175.0,
        };
        let m = rules.weather_season_multiplier;
        assert_eq!(storm_season(oslo, january, &rules), m);
        assert_eq!(storm_season(oslo, july, &rules), 1.0);
        assert_eq!(storm_season(auckland, july, &rules), m);
        assert_eq!(storm_season(auckland, january, &rules), 1.0);
    }

    #[test]
    fn a_closure_cancels_only_inside_its_window() {
        let mut d = Disruptions::default();
        d.windows
            .insert(AirportId(1), vec![(MINUTES_PER_DAY, 3 * MINUTES_PER_DAY, 0.5)]);
        assert_eq!(d.cancel_chance(AirportId(1), AirportId(2), 0), 0.0);
        assert_eq!(d.cancel_chance(AirportId(2), AirportId(1), MINUTES_PER_DAY), 0.5);
        assert_eq!(d.cancel_chance(AirportId(1), AirportId(2), 3 * MINUTES_PER_DAY), 0.0);
    }
}
