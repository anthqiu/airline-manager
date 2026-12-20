//! Airport importance: a traffic score for each airport and its world rank.
//!
//! Used only by the map, to size airport dots and to decide which IATA codes
//! to label first. It is computed once when the base data loads and does not
//! feed back into the simulation. See `[map.importance]` in `rules.toml`.

use serde::Serialize;

use crate::airport::{Airport, AirportSize};
use crate::city::City;
use crate::ids::CityId;
use crate::rules::ImportanceRules;

/// Importance tier of an airport on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum AirportTier {
    /// Among the busiest airports in the world (rank up to `world_top_rank`).
    WorldTop,
    /// Ranked up to `world_major_rank`.
    WorldMajor,
    /// Every other airport.
    Other,
}

/// Estimated traffic and rank of one airport.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AirportImportance {
    /// Traffic score: the city's score times the airport's share of it, times
    /// the airport's runway weight to the power `hub_exponent`.
    /// Zero for airports that serve no city. Unitless; only the order matters.
    pub traffic_score: f64,
    /// World rank, 1 = busiest. Airports that serve no city rank last.
    pub rank: u32,
    /// Tier from the rank.
    pub tier: AirportTier,
}

/// Estimates every airport's traffic and ranks them worldwide.
///
/// # Arguments
/// * `airports` - All airports, indexed by ID.
/// * `airport_city` - The city each airport serves, indexed by airport ID.
/// * `cities` - All cities, indexed by ID.
/// * `rules` - Weights and tier ranks.
///
/// # Returns
/// One entry per airport, indexed by airport ID.
///
/// # Determinism
/// Uses `libm::pow`; sums in airport order and sorts by score then ID.
pub fn rank_airports(
    airports: &[Airport],
    airport_city: &[Option<CityId>],
    cities: &[City],
    rules: &ImportanceRules,
) -> Vec<AirportImportance> {
    let city_count = cities.len();
    let city_traffic: Vec<f64> = cities.iter().map(|c| city_score(c, rules)).collect();
    let weights: Vec<f64> = airports.iter().map(|a| airport_weight(a, rules)).collect();
    let mut city_weight = vec![0.0_f64; city_count];
    let mut city_airports = vec![0_u32; city_count];
    for (airport, city) in airports.iter().zip(airport_city) {
        if let Some(city) = city {
            city_weight[city.index()] += weights[airport.id.index()];
            city_airports[city.index()] += 1;
        }
    }
    let traffic: Vec<f64> = airports
        .iter()
        .zip(airport_city)
        .map(|(airport, city)| {
            let Some(city) = city else {
                return 0.0;
            };
            let c = city.index();
            // Split evenly when no airport of the city has runway data.
            let share = if city_weight[c] > 0.0 {
                weights[airport.id.index()] / city_weight[c]
            } else {
                1.0 / f64::from(city_airports[c].max(1))
            };
            // Hubs are busier than their city alone suggests: weight the
            // score by the airport's own runway weight as well.
            city_traffic[c] * share * libm::pow(weights[airport.id.index()], rules.hub_exponent)
        })
        .collect();
    let mut order: Vec<usize> = (0..airports.len()).collect();
    order.sort_by(|&a, &b| traffic[b].total_cmp(&traffic[a]).then(a.cmp(&b)));
    let mut result = vec![
        AirportImportance {
            traffic_score: 0.0,
            rank: 0,
            tier: AirportTier::Other,
        };
        airports.len()
    ];
    for (position, &i) in order.iter().enumerate() {
        // Airport count is bounded far below u32::MAX by the CSV loader.
        let rank = position as u32 + 1;
        let tier = if traffic[i] <= 0.0 {
            AirportTier::Other
        } else if rank <= rules.world_top_rank {
            AirportTier::WorldTop
        } else if rank <= rules.world_major_rank {
            AirportTier::WorldMajor
        } else {
            AirportTier::Other
        };
        result[i] = AirportImportance {
            traffic_score: traffic[i],
            rank,
            tier,
        };
    }
    result
}

/// Traffic score of a city: `population_millions ^ a * income_index ^ b *
/// (business_index + tourism_index) / 2`.
fn city_score(city: &City, rules: &ImportanceRules) -> f64 {
    libm::pow(city.population_millions(), rules.city_population_exponent)
        * libm::pow(city.income_index, rules.city_income_exponent)
        * (city.business_index + city.tourism_index)
        / 2.0
}

/// Share weight of an airport within its city.
fn airport_weight(airport: &Airport, rules: &ImportanceRules) -> f64 {
    let runway = f64::from(airport.longest_runway_ft.unwrap_or(0)) / 10_000.0;
    let extra = f64::from(airport.long_runway_count.saturating_sub(1));
    let size = match airport.size {
        AirportSize::Large => 1.0,
        AirportSize::Medium => rules.medium_airport_weight,
    };
    libm::pow(runway, rules.runway_length_exponent) * (1.0 + rules.extra_long_runway_weight * extra) * size
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::LatLon;
    use crate::ids::AirportId;

    fn airport(id: u32, runway_ft: u32, long_runways: u32) -> Airport {
        Airport {
            id: AirportId(id),
            iata_code: format!("A{id:02}"),
            icao_code: String::new(),
            name: String::new(),
            municipality: String::new(),
            iso_country: "XX".into(),
            position: LatLon {
                lat_deg: 0.0,
                lon_deg: 0.0,
            },
            elevation_ft: None,
            size: AirportSize::Large,
            longest_runway_ft: Some(runway_ft),
            long_runway_count: long_runways,
        }
    }

    fn city(id: u32) -> City {
        City {
            id: CityId(id),
            code: format!("C{id:02}"),
            name: String::new(),
            iso_country: "XX".into(),
            region: String::new(),
            position: LatLon {
                lat_deg: 0.0,
                lon_deg: 0.0,
            },
            population_thousands: 1000,
            income_index: 1.0,
            business_index: 1.0,
            tourism_index: 1.0,
            season_curve: 0,
            airports: Vec::new(),
        }
    }

    const RULES: ImportanceRules = ImportanceRules {
        runway_length_exponent: 2.0,
        extra_long_runway_weight: 0.5,
        medium_airport_weight: 0.3,
        world_top_rank: 1,
        world_major_rank: 2,
        city_population_exponent: 1.0,
        city_income_exponent: 1.0,
        hub_exponent: 0.0,
    };

    #[test]
    fn the_long_runway_hub_gets_most_of_its_city() {
        // City 0 has a hub (0) and a small field (1); city 1 has airport 2; airport 3 serves none.
        let airports = vec![
            airport(0, 12_000, 4),
            airport(1, 6_000, 1),
            airport(2, 8_000, 1),
            airport(3, 9_000, 1),
        ];
        let served = vec![Some(CityId(0)), Some(CityId(0)), Some(CityId(1)), None];
        let ranks = rank_airports(&airports, &served, &[city(0), city(1)], &RULES);
        assert_eq!(ranks.iter().map(|r| r.rank).collect::<Vec<_>>(), vec![2, 3, 1, 4]);
        assert_eq!(ranks[2].tier, AirportTier::WorldTop);
        assert_eq!(ranks[0].tier, AirportTier::WorldMajor);
        assert_eq!(ranks[1].tier, AirportTier::Other);
        assert_eq!(ranks[3].tier, AirportTier::Other);
        let city_total = ranks[0].traffic_score + ranks[1].traffic_score;
        assert!((city_total - 1.0).abs() < 1e-9);
        assert!(ranks[0].traffic_score > 9.0 * ranks[1].traffic_score);
    }
}
