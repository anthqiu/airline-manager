//! The static game data: everything loaded from `data/` that does not change
//! while a game runs.
//!
//! Callers embed or read the files and hand their contents to
//! [`GameData::load`] as strings; this crate does no file IO.

use std::collections::BTreeMap;

use crate::aircraft_type::{AircraftType, parse_aircraft_types_csv};
use crate::airport::{Airport, parse_airports_csv};
use crate::city::{City, parse_cities_csv};
use crate::demand::{Market, build_markets};
use crate::error::DataError;
use crate::ids::{AircraftTypeId, AirportId, CityId, MarketId};
use crate::rules::Rules;
use crate::seasonality::{SeasonCurve, parse_seasonality_csv};

/// The text of every base data file.
#[derive(Debug, Clone, Copy)]
pub struct DataSources<'a> {
    /// `airports.csv`.
    pub airports_csv: &'a str,
    /// `cities.csv`.
    pub cities_csv: &'a str,
    /// `aircraft_types.csv`.
    pub aircraft_types_csv: &'a str,
    /// `seasonality.csv`.
    pub seasonality_csv: &'a str,
    /// `rules.toml`.
    pub rules_toml: &'a str,
}

/// Static game data with lookup tables.
#[derive(Debug, Clone)]
pub struct GameData {
    /// All airports, indexed by [`AirportId`].
    pub airports: Vec<Airport>,
    /// All cities, indexed by [`CityId`].
    pub cities: Vec<City>,
    /// All aircraft types, indexed by [`AircraftTypeId`].
    pub aircraft_types: Vec<AircraftType>,
    /// Season curves, indexed by [`City::season_curve`].
    pub season_curves: Vec<SeasonCurve>,
    /// Index of the curve business demand follows.
    pub business_curve: usize,
    /// Gameplay rules.
    pub rules: Rules,
    /// Every directional city-pair market, indexed by [`MarketId`].
    pub markets: Vec<Market>,
    /// The city each airport serves, if any.
    pub airport_city: Vec<Option<CityId>>,
    airport_by_code: BTreeMap<String, AirportId>,
    type_by_code: BTreeMap<String, AircraftTypeId>,
    market_by_pair: BTreeMap<(CityId, CityId), MarketId>,
}

impl GameData {
    /// Parses, validates and cross-links all base data files.
    ///
    /// # Errors
    /// The first [`DataError`] found, naming the file and row.
    pub fn load(sources: &DataSources<'_>) -> Result<GameData, DataError> {
        let airports = parse_airports_csv(sources.airports_csv)?;
        let airport_by_code: BTreeMap<String, AirportId> =
            airports.iter().map(|a| (a.iata_code.clone(), a.id)).collect();
        let season_curves = parse_seasonality_csv(sources.seasonality_csv)?;
        let curve_names: Vec<String> = season_curves.iter().map(|c| c.name.clone()).collect();
        let cities = parse_cities_csv(sources.cities_csv, &airport_by_code, &curve_names)?;
        let aircraft_types = parse_aircraft_types_csv(sources.aircraft_types_csv)?;
        let type_by_code = aircraft_types.iter().map(|t| (t.type_code.clone(), t.id)).collect();
        let rules = Rules::from_toml(sources.rules_toml)?;
        let business_curve = curve_names
            .iter()
            .position(|n| *n == rules.demand.business.season_curve)
            .ok_or_else(|| DataError::OutOfRange {
                file: "rules.toml",
                field: "demand.business.season_curve".into(),
                reason: format!("unknown season curve {}", rules.demand.business.season_curve),
            })?;
        let mut airport_city = vec![None; airports.len()];
        for city in &cities {
            for airport in &city.airports {
                airport_city[airport.index()] = Some(city.id);
            }
        }
        let markets = build_markets(&cities, &rules);
        let market_by_pair = markets.iter().map(|m| ((m.origin, m.destination), m.id)).collect();
        Ok(GameData {
            airports,
            cities,
            aircraft_types,
            season_curves,
            business_curve,
            rules,
            markets,
            airport_city,
            airport_by_code,
            type_by_code,
            market_by_pair,
        })
    }

    /// Looks up an airport by IATA code.
    pub fn airport_id(&self, iata_code: &str) -> Option<AirportId> {
        self.airport_by_code.get(iata_code).copied()
    }

    /// Looks up an aircraft type by code.
    pub fn aircraft_type_id(&self, type_code: &str) -> Option<AircraftTypeId> {
        self.type_by_code.get(type_code).copied()
    }

    /// The market from `origin` to `destination`, if the pair has demand.
    pub fn market_id(&self, origin: CityId, destination: CityId) -> Option<MarketId> {
        self.market_by_pair.get(&(origin, destination)).copied()
    }

    /// The airport with this ID.
    ///
    /// # Panics
    /// If the ID did not come from this data set.
    pub fn airport(&self, id: AirportId) -> &Airport {
        &self.airports[id.index()]
    }

    /// The aircraft type with this ID.
    ///
    /// # Panics
    /// If the ID did not come from this data set.
    pub fn aircraft_type(&self, id: AircraftTypeId) -> &AircraftType {
        &self.aircraft_types[id.index()]
    }

    /// The city with this ID.
    ///
    /// # Panics
    /// If the ID did not come from this data set.
    pub fn city(&self, id: CityId) -> &City {
        &self.cities[id.index()]
    }

    /// The market with this ID.
    ///
    /// # Panics
    /// If the ID did not come from this data set.
    pub fn market(&self, id: MarketId) -> &Market {
        &self.markets[id.index()]
    }
}
