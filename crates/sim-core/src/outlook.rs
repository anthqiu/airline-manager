//! Economy and demand outlook queries.
//!
//! Read-only views for the economy screen and the demand charts of routes:
//! the history of the business-cycle indices (from the turn reports), their
//! projection over the next months with an uncertainty band (see
//! [`EconomyState::forecast`](crate::economy::EconomyState::forecast)), the
//! season curves, and the expected demand of a list of stops month by month.

use serde::Serialize;

use crate::calendar::GameDate;
use crate::demand::{SegmentDemand, month_conditions, monthly_demand};
use crate::economy::{EconomyForecast, EconomyPhase, ForecastPoint};
use crate::events::{EventFrequency, EventScope, WorldEvent, affected_airports};
use crate::game_data::GameData;
use crate::ids::{AirlineId, AirportId, RegionId};
use crate::report::TurnReport;
use crate::revenue::stop_markets;
use crate::world::World;

/// How many months ahead the phase of a cycle is judged on.
const PHASE_LOOKAHEAD_MONTHS: usize = 6;

/// One past month of an index.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct IndexPoint {
    /// The month.
    pub date: GameDate,
    /// Index value (1.0 = neutral).
    pub value: f64,
}

/// One projected month of an index.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ForecastMonth {
    /// The month.
    pub date: GameDate,
    /// Expected value and band.
    pub point: ForecastPoint,
}

/// History, current value and forecast of one index.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct IndexOutlook {
    /// Value in the last simulated month.
    pub current: f64,
    /// Where the cycle stands.
    pub phase: EconomyPhase,
    /// Every simulated month, oldest first.
    pub history: Vec<IndexPoint>,
    /// The months ahead, starting with the next month to be simulated.
    pub forecast: Vec<ForecastMonth>,
}

/// Outlook of one economic region.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RegionOutlook {
    /// The region.
    pub region: RegionId,
    /// Its key, e.g. `europe_central_asia`; the UI translates it.
    pub key: String,
    /// Its business-cycle index.
    pub index: IndexOutlook,
    /// Long-run demand growth on top of the world rate. Unit: fraction per year.
    pub growth_offset_per_year: f64,
    /// Cities in the region.
    pub cities: u32,
}

/// A season curve for display.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SeasonCurveView {
    /// Curve key, e.g. `north_warm`; the UI translates it.
    pub name: String,
    /// Demand multiplier of each month, January first.
    pub factors: Vec<f64>,
    /// Cities whose leisure demand follows the curve.
    pub cities: u32,
}

/// Everything the economy screen shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EconomyOutlook {
    /// The next month to be simulated.
    pub next_month: GameDate,
    /// World business-cycle index.
    pub world: IndexOutlook,
    /// Fuel price index.
    pub fuel: IndexOutlook,
    /// Every region, in ID order.
    pub regions: Vec<RegionOutlook>,
    /// World demand growth per year (sandbox setting). Unit: fraction.
    pub demand_growth_per_year: f64,
    /// Every season curve, in data file order.
    pub season_curves: Vec<SeasonCurveView>,
    /// Key of the curve business demand follows.
    pub business_curve: String,
    /// The player's airline, which may change the setting.
    pub player: AirlineId,
    /// How often random events happen (sandbox setting).
    pub random_events: EventFrequency,
    /// Events of the last month, and epidemics still in progress.
    pub events: Vec<EventView>,
}

/// A random event, with what the UI needs to name it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EventView {
    /// The event.
    pub event: WorldEvent,
    /// Where it is, for display: the airport's IATA code, the country's ISO
    /// code, the volcano's name or the region's key; empty for the world.
    pub place: String,
    /// Airports of the player's open routes it closed.
    pub player_airports: u32,
}

/// Expected demand of a list of stops in one month ahead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct DemandOutlookMonth {
    /// The month.
    pub date: GameDate,
    /// Expected demand of every market between the stops, both directions,
    /// all carriers, at the suggested fare. Unit: passengers per month.
    pub expected: u32,
    /// The same with every economy index at the low edge of its band.
    pub low: u32,
    /// The same with every economy index at the high edge of its band.
    pub high: u32,
    /// Business passengers in `expected`.
    pub business: u32,
}

fn forecast_of(world: &World, data: &GameData) -> EconomyForecast {
    world
        .economy
        .forecast(world.date.turn_index(), world.settings.volatility, &data.rules.economy)
}

fn index_outlook(
    current: f64,
    history: Vec<IndexPoint>,
    forecast: &[ForecastPoint],
    next: GameDate,
    neutral_band: f64,
) -> IndexOutlook {
    let ahead = forecast
        .get(PHASE_LOOKAHEAD_MONTHS - 1)
        .or(forecast.last())
        .map_or(current, |p| p.expected);
    IndexOutlook {
        current,
        phase: EconomyPhase::classify(current, ahead, neutral_band),
        history,
        forecast: forecast
            .iter()
            .enumerate()
            .map(|(k, &point)| ForecastMonth {
                date: GameDate::from_turn_index(next.turn_index() + k as u32),
                point,
            })
            .collect(),
    }
}

/// Builds the economy screen: indices with history and forecast, regions,
/// season curves and random events.
///
/// # Arguments
/// * `world` - The current world.
/// * `reports` - Reports of the months played, oldest first.
/// * `player` - The player's airline, to tell which events reach its network.
pub fn economy_outlook(world: &World, data: &GameData, reports: &[TurnReport], player: AirlineId) -> EconomyOutlook {
    let forecast = forecast_of(world, data);
    let next = world.date;
    let band = data.rules.economy.phase_neutral_band;
    let series = |value: &dyn Fn(&TurnReport) -> Option<f64>| -> Vec<IndexPoint> {
        reports
            .iter()
            .filter_map(|r| value(r).map(|v| IndexPoint { date: r.date, value: v }))
            .collect()
    };
    let economy = &world.economy;
    let regions = data
        .rules
        .economy
        .regions
        .iter()
        .enumerate()
        .map(|(i, rule)| {
            let id = RegionId(i as u32);
            RegionOutlook {
                region: id,
                key: rule.key.clone(),
                index: index_outlook(
                    economy.region_index(id),
                    series(&|r| r.region_indices.get(i).copied()),
                    &forecast.regions[i],
                    next,
                    band,
                ),
                growth_offset_per_year: rule.growth_offset_per_year,
                cities: data.city_region.iter().filter(|&&r| r == id).count() as u32,
            }
        })
        .collect();
    let season_curves = data
        .season_curves
        .iter()
        .enumerate()
        .map(|(i, c)| SeasonCurveView {
            name: c.name.clone(),
            factors: c.factors.to_vec(),
            cities: data.cities.iter().filter(|city| city.season_curve == i).count() as u32,
        })
        .collect();
    EconomyOutlook {
        next_month: next,
        world: index_outlook(
            economy.business_index,
            series(&|r| Some(r.business_index)),
            &forecast.world,
            next,
            band,
        ),
        fuel: index_outlook(
            economy.fuel_index,
            series(&|r| Some(r.fuel_index)),
            &forecast.fuel,
            next,
            band,
        ),
        regions,
        demand_growth_per_year: world.settings.demand_growth_per_year,
        season_curves,
        business_curve: data.season_curves[data.business_curve].name.clone(),
        player,
        random_events: world.settings.random_events,
        events: event_views(world, data, player),
    }
}

/// The world's events as the economy screen lists them, ongoing epidemics
/// first, then by kind.
fn event_views(world: &World, data: &GameData, player: AirlineId) -> Vec<EventView> {
    let served: std::collections::BTreeSet<AirportId> = world
        .open_routes(player)
        .flat_map(|r| r.stops.iter().copied())
        .collect();
    let mut views: Vec<EventView> = world
        .events
        .iter()
        .map(|event| {
            let place = match &event.scope {
                EventScope::Airport { airport } => data.airport(*airport).iata_code.clone(),
                EventScope::Country { iso_country } => iso_country.clone(),
                EventScope::Volcano { name, .. } => name.clone(),
                EventScope::Region { key, .. } => key.clone(),
                EventScope::World => String::new(),
            };
            let player_airports = affected_airports(&event.scope, data)
                .iter()
                .filter(|a| served.contains(a))
                .count() as u32;
            EventView {
                event: event.clone(),
                place,
                player_airports,
            }
        })
        .collect();
    views.sort_by_key(|v| (v.event.disruption.is_some(), v.player_airports == 0));
    views
}

/// Expected demand between a list of stops over the forecast months: the
/// season, growth and projected economy terms at the suggested fare.
///
/// # Arguments
/// * `world` - The current world.
/// * `stops` - Airports in outbound order.
///
/// # Returns
/// One entry per forecast month; empty if no pair of stops is a market.
///
/// # Determinism
/// Uses `libm` through [`monthly_demand`]; no RNG.
pub fn demand_outlook(world: &World, data: &GameData, stops: &[AirportId]) -> Vec<DemandOutlookMonth> {
    let markets = stop_markets(data, stops);
    if markets.is_empty() {
        return Vec::new();
    }
    let forecast = forecast_of(world, data);
    let reference = SegmentDemand {
        business: 1.0,
        leisure: 1.0,
    };
    let growth = world.settings.demand_growth_per_year;
    (0..forecast.world.len())
        .map(|k| {
            let date = GameDate::from_turn_index(world.date.turn_index() + k as u32);
            let total = |pick: fn(&ForecastPoint) -> f64| {
                let conditions = month_conditions(data, date, growth, pick(&forecast.world[k]), |r| {
                    forecast.regions.get(r.index()).map_or(1.0, |f| pick(&f[k]))
                });
                let mut sum = SegmentDemand::default();
                for &id in &markets {
                    let m = data.market(id);
                    let d = monthly_demand(
                        m,
                        data.city(m.origin),
                        data.city(m.destination),
                        reference,
                        &conditions,
                        &data.rules,
                    );
                    sum.business += d.business;
                    sum.leisure += d.leisure;
                }
                sum
            };
            let expected = total(|p| p.expected);
            DemandOutlookMonth {
                date,
                expected: expected.total().round() as u32,
                low: total(|p| p.low).total().round() as u32,
                high: total(|p| p.high).total().round() as u32,
                business: expected.business.round() as u32,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_lookahead_is_within_the_default_forecast() {
        let rules = crate::rules::Rules::from_toml(include_str!("../../../data/rules.toml")).unwrap();
        assert!(PHASE_LOOKAHEAD_MONTHS <= rules.economy.forecast_months as usize);
    }
}
