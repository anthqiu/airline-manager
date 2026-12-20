//! Passenger demand between cities (turn pipeline stage 6).
//!
//! Demand uses the gravity model of the gameplay design doc, "Route planning
//! and demand model", computed separately for business and leisure travel:
//!
//! ```text
//! D = k * (Pa * Pb)^alpha * (Ia * Ib)^gamma / d^beta * air(d) * index * S(m) * econ * growth * (p / p0)^elasticity
//! ```
//!
//! The gravity term counts intercity travel by every mode; `air(d)` is
//! [`air_share`], the part of it that flies, per segment. This is an addition
//! to the formula of the design doc: on short pairs most travellers take road
//! or rail.
//!
//! The part that does not change month to month (everything up to `index`)
//! is the [`Market`] baseline, built once when the game data loads. Each month
//! [`monthly_demand`] multiplies in the season, economy, growth and price terms.

use serde::Serialize;

use crate::city::City;
use crate::geo::great_circle_km;
use crate::ids::{CityId, MarketId};
use crate::rules::Rules;
use crate::seasonality::SeasonCurve;

/// A directional city pair with air travel demand.
#[derive(Debug, Clone, PartialEq)]
pub struct Market {
    /// Dense ID; equals the market's index in [`GameData::markets`](crate::game_data::GameData::markets).
    pub id: MarketId,
    /// City the passengers start from.
    pub origin: CityId,
    /// City the passengers travel to.
    pub destination: CityId,
    /// Great-circle distance between the city centres. Unit: km.
    pub distance_km: f64,
    /// Business passengers per month before season, economy, growth and price terms.
    pub base_business: f64,
    /// Leisure passengers per month before season, economy, growth and price terms.
    pub base_leisure: f64,
    /// Reference one-way fare at this distance. Unit: cents.
    pub reference_fare_cents: i64,
}

/// Passengers per month of one market, split by segment.
///
/// Values are expectations (fractional); they are rounded only when stored.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct SegmentDemand {
    /// Business travellers.
    pub business: f64,
    /// Leisure travellers.
    pub leisure: f64,
}

impl SegmentDemand {
    /// Both segments together.
    pub fn total(self) -> f64 {
        self.business + self.leisure
    }

    /// Multiplies both segments by `factor`.
    pub fn scaled(self, factor: f64) -> SegmentDemand {
        SegmentDemand {
            business: self.business * factor,
            leisure: self.leisure * factor,
        }
    }
}

/// Builds every market between the given cities.
///
/// A directional pair becomes a market when its distance lies within the
/// rules' limits, its population product exceeds the threshold and its
/// baseline demand reaches `min_monthly_passengers`. Markets are
/// ordered by origin then destination city ID.
///
/// # Determinism
/// Uses `libm::pow`; iterates cities in ID order.
pub fn build_markets(cities: &[City], rules: &Rules) -> Vec<Market> {
    let d = &rules.demand;
    let mut markets = Vec::new();
    for origin in cities {
        for destination in cities {
            if origin.id == destination.id {
                continue;
            }
            let distance_km = great_circle_km(origin.position, destination.position);
            let population_product = origin.population_millions() * destination.population_millions();
            if distance_km < d.min_distance_km
                || distance_km > d.max_distance_km
                || population_product < d.min_population_product
            {
                continue;
            }
            let gravity = libm::pow(population_product, d.population_exponent)
                * libm::pow(origin.income_index * destination.income_index, d.income_exponent)
                / libm::pow(distance_km, d.distance_exponent);
            let business_index = libm::sqrt(origin.business_index * destination.business_index);
            let leisure_index = libm::sqrt(origin.tourism_index * destination.tourism_index);
            let base_business = d.business.scale
                * gravity
                * business_index
                * air_share(
                    distance_km,
                    d.business.air_share_midpoint_km,
                    d.business.air_share_width_km,
                );
            let base_leisure = d.leisure.scale
                * gravity
                * leisure_index
                * air_share(
                    distance_km,
                    d.leisure.air_share_midpoint_km,
                    d.leisure.air_share_width_km,
                );
            if base_business + base_leisure < d.min_monthly_passengers {
                continue;
            }
            // Market count is bounded by cities^2, far below u32::MAX for any
            // data set the game can load.
            let id = MarketId(markets.len() as u32);
            markets.push(Market {
                id,
                origin: origin.id,
                destination: destination.id,
                distance_km,
                base_business,
                base_leisure,
                reference_fare_cents: rules.reference_fare_cents(distance_km),
            });
        }
    }
    markets
}

/// Share of a city pair's intercity travel that goes by air.
///
/// A logistic curve in distance: `1 / (1 + exp(-(d - midpoint) / width))`.
///
/// # Arguments
/// * `distance_km` - Great-circle distance between the cities.
/// * `midpoint_km` - Distance at which half of the travel flies.
/// * `width_km` - Spread of the curve; must be positive.
///
/// # Returns
/// A share in `(0, 1)`.
///
/// # Determinism
/// Uses `libm::exp`.
pub fn air_share(distance_km: f64, midpoint_km: f64, width_km: f64) -> f64 {
    1.0 / (1.0 + libm::exp(-(distance_km - midpoint_km) / width_km))
}

/// The month-specific conditions [`monthly_demand`] needs.
#[derive(Debug, Clone, Copy)]
pub struct DemandConditions<'a> {
    /// Zero-based month of the year.
    pub month_index: usize,
    /// Business-cycle index of the internal economy (1.0 = neutral).
    pub business_index: f64,
    /// Growth multiplier since the start of the game (1.0 in year 1).
    pub growth: f64,
    /// All season curves, indexed like [`City::season_curve`].
    pub curves: &'a [SeasonCurve],
    /// Index of the curve business demand follows.
    pub business_curve: usize,
}

/// Computes one market's demand for one month.
///
/// # Arguments
/// * `market` - The market.
/// * `origin`, `destination` - Its two cities.
/// * `fare_ratio` - Average perceived fare divided by the reference fare, per
///   segment (1.0 when the market is served at the reference fare).
/// * `conditions` - Month, economy and growth terms.
/// * `rules` - Elasticities and economy sensitivities.
///
/// # Returns
/// Expected passengers per month, before market noise and before the share
/// split between airlines.
///
/// # Determinism
/// Uses `libm::pow`; no RNG.
pub fn monthly_demand(
    market: &Market,
    origin: &City,
    destination: &City,
    fare_ratio: SegmentDemand,
    conditions: &DemandConditions<'_>,
    rules: &Rules,
) -> SegmentDemand {
    let d = &rules.demand;
    let month = conditions.month_index;
    let business_season = conditions.curves[conditions.business_curve].factors[month];
    let leisure_season = 0.5
        * (conditions.curves[origin.season_curve].factors[month]
            + conditions.curves[destination.season_curve].factors[month]);
    let short_haul = if market.distance_km < d.short_haul_km {
        d.short_haul_elasticity_factor
    } else {
        1.0
    };
    let economy = |sensitivity: f64| (1.0 + sensitivity * (conditions.business_index - 1.0)).max(0.0);
    let price = |ratio: f64, elasticity: f64| {
        if ratio > 0.0 {
            libm::pow(ratio, elasticity * short_haul)
        } else {
            1.0
        }
    };
    SegmentDemand {
        business: market.base_business
            * business_season
            * economy(d.business.economy_sensitivity)
            * conditions.growth
            * price(fare_ratio.business, d.business.elasticity),
        leisure: market.base_leisure
            * leisure_season
            * economy(d.leisure.economy_sensitivity)
            * conditions.growth
            * price(fare_ratio.leisure, d.leisure.elasticity),
    }
}

/// Multiplier for a route in its `months_operated`-th month (0 = first month).
pub fn ramp_up_factor(months_operated: u32, rules: &Rules) -> f64 {
    rules
        .demand
        .ramp_up
        .get(months_operated as usize)
        .copied()
        .unwrap_or(1.0)
}

/// Demand growth multiplier for an in-game year (1.0 in year 1).
///
/// # Determinism
/// Uses `libm::pow`.
pub fn growth_factor(year: u32, growth_per_year: f64) -> f64 {
    libm::pow(1.0 + growth_per_year, f64::from(year.saturating_sub(1)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::LatLon;
    use crate::ids::AirportId;

    const RULES_TOML: &str = include_str!("../../../data/rules.toml");

    fn city(id: u32, lon_deg: f64, population_thousands: u32) -> City {
        City {
            id: CityId(id),
            code: format!("C{id}"),
            name: format!("City {id}"),
            iso_country: "XX".into(),
            region: "test".into(),
            position: LatLon { lat_deg: 0.0, lon_deg },
            population_thousands,
            income_index: 1.0,
            business_index: 1.0,
            tourism_index: 1.0,
            season_curve: 0,
            airports: vec![AirportId(id)],
        }
    }

    fn flat() -> Vec<SeasonCurve> {
        vec![SeasonCurve {
            name: "flat".into(),
            factors: [1.0; 12],
        }]
    }

    fn conditions(curves: &[SeasonCurve]) -> DemandConditions<'_> {
        DemandConditions {
            month_index: 0,
            business_index: 1.0,
            growth: 1.0,
            curves,
            business_curve: 0,
        }
    }

    #[test]
    fn air_share_matches_the_survey_points() {
        let rules = Rules::from_toml(RULES_TOML).unwrap();
        let (b, l) = (&rules.demand.business, &rules.demand.leisure);
        let leisure = |km| air_share(km, l.air_share_midpoint_km, l.air_share_width_km);
        let business = |km| air_share(km, b.air_share_midpoint_km, b.air_share_width_km);
        // Band midpoints: 500-749 mi = 1005 km, 1000-1499 mi = 2010 km, 750-1500 mi = 1810 km.
        assert!((leisure(1005.0) - 0.34).abs() < 0.01);
        assert!((leisure(2010.0) - 0.66).abs() < 0.01);
        assert!((business(1005.0) - 0.64).abs() < 0.01);
        assert!((business(1810.0) - 0.85).abs() < 0.01);
        assert!(leisure(300.0) < 0.2 && leisure(8000.0) > 0.99);
    }

    #[test]
    fn markets_skip_pairs_that_are_too_close() {
        let rules = Rules::from_toml(RULES_TOML).unwrap();
        // 1 degree of longitude at the equator is about 111 km, below the 150 km minimum.
        let cities = [city(0, 0.0, 1000), city(1, 1.0, 1000), city(2, 10.0, 1000)];
        let markets = build_markets(&cities, &rules);
        assert!(markets.iter().all(|m| m.distance_km >= 150.0));
        assert_eq!(markets.len(), 4);
    }

    #[test]
    fn bigger_cities_and_shorter_distances_mean_more_demand() {
        let rules = Rules::from_toml(RULES_TOML).unwrap();
        let cities = [
            city(0, 0.0, 1000),
            city(1, 10.0, 1000),
            city(2, 20.0, 1000),
            city(3, 10.0, 4000),
        ];
        let markets = build_markets(&cities, &rules);
        let find = |o: u32, d: u32| {
            markets
                .iter()
                .find(|m| m.origin == CityId(o) && m.destination == CityId(d))
                .unwrap()
        };
        assert!(find(0, 1).base_leisure > find(0, 2).base_leisure);
        assert!(find(0, 3).base_business > find(0, 1).base_business);
    }

    #[test]
    fn higher_fares_lower_demand_with_the_configured_elasticity() {
        let rules = Rules::from_toml(RULES_TOML).unwrap();
        let cities = [city(0, 0.0, 1000), city(1, 20.0, 1000)];
        let markets = build_markets(&cities, &rules);
        let curves = flat();
        let at = |ratio: f64| {
            monthly_demand(
                &markets[0],
                &cities[0],
                &cities[1],
                SegmentDemand {
                    business: ratio,
                    leisure: ratio,
                },
                &conditions(&curves),
                &rules,
            )
        };
        let base = at(1.0);
        let dearer = at(1.1);
        // About 2200 km: long haul, so no short-haul elasticity factor.
        let expected = libm::pow(1.1, rules.demand.leisure.elasticity);
        assert!((dearer.leisure / base.leisure - expected).abs() < 1e-12);
        assert!(dearer.business < base.business);
        assert!(base.leisure > 0.0);
    }

    #[test]
    fn ramp_up_reaches_full_demand() {
        let rules = Rules::from_toml(RULES_TOML).unwrap();
        assert_eq!(ramp_up_factor(0, &rules), 0.5);
        assert_eq!(ramp_up_factor(3, &rules), 1.0);
        assert_eq!(growth_factor(1, 0.02), 1.0);
        assert!((growth_factor(3, 0.02) - 1.0404).abs() < 1e-12);
    }
}
