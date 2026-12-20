//! Cities and the `cities.csv` loader.
//!
//! Cities are the demand side of the model: every passenger travels from one
//! city to another, and a city may be served by several airports. See the
//! gameplay design doc, "Route planning and demand model".

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::error::DataError;
use crate::geo::LatLon;
use crate::ids::{AirportId, CityId};

const FILE: &str = "cities.csv";

/// A city from the base data.
#[derive(Debug, Clone, PartialEq)]
pub struct City {
    /// Dense ID; equals the city's index in the loaded list.
    pub id: CityId,
    /// Short key, usually the IATA metropolitan code, e.g. `LON`.
    pub code: String,
    /// Display name.
    pub name: String,
    /// ISO 3166-1 alpha-2 country code.
    pub iso_country: String,
    /// Region key; a scenario plays in one or more regions.
    pub region: String,
    /// City centre.
    pub position: LatLon,
    /// Metropolitan population at the start of the game. Unit: thousands of people.
    pub population_thousands: u32,
    /// Income per head relative to the reference (1.0). Design assumption.
    pub income_index: f64,
    /// Propensity to generate and attract business travel (1.0 = average).
    pub business_index: f64,
    /// Attractiveness for leisure travel (1.0 = average).
    pub tourism_index: f64,
    /// Index into the season curve list for this city's leisure demand.
    pub season_curve: usize,
    /// Airports that serve the city, in file order.
    pub airports: Vec<AirportId>,
}

impl City {
    /// Population in millions, the unit of the gravity model.
    pub fn population_millions(&self) -> f64 {
        f64::from(self.population_thousands) / 1000.0
    }
}

#[derive(Deserialize)]
struct CityRow {
    city_code: String,
    name: String,
    iso_country: String,
    region: String,
    latitude_deg: f64,
    longitude_deg: f64,
    population_thousands: u32,
    income_index: f64,
    business_index: f64,
    tourism_index: f64,
    season_curve: String,
    airport_codes: String,
}

/// Parses the contents of `cities.csv`.
///
/// # Arguments
/// * `csv_text` - The whole file, including the header row.
/// * `airport_ids` - IATA code to airport ID, for the `airport_codes` column.
/// * `curve_names` - Season curve names in curve-list order.
///
/// # Errors
/// [`DataError::Csv`] for malformed rows, [`DataError::OutOfRange`] for
/// unknown airports or curves, an airport claimed by two cities, a city with no
/// airport, a duplicate code, bad coordinates or non-positive indices.
pub fn parse_cities_csv(
    csv_text: &str,
    airport_ids: &BTreeMap<String, AirportId>,
    curve_names: &[String],
) -> Result<Vec<City>, DataError> {
    let mut reader = csv::Reader::from_reader(csv_text.as_bytes());
    let mut cities: Vec<City> = Vec::new();
    let mut claimed: BTreeMap<AirportId, String> = BTreeMap::new();
    for (index, row) in reader.deserialize::<CityRow>().enumerate() {
        let row = row.map_err(|source| DataError::Csv { file: FILE, source })?;
        let out_of_range = |reason: String| DataError::OutOfRange {
            file: FILE,
            field: format!("row {} ({})", index + 2, row.city_code),
            reason,
        };
        if !(-90.0..=90.0).contains(&row.latitude_deg) || !(-180.0..=180.0).contains(&row.longitude_deg) {
            return Err(out_of_range(
                "latitude must be within ±90 and longitude within ±180".into(),
            ));
        }
        if [row.income_index, row.business_index, row.tourism_index]
            .iter()
            .any(|v| !v.is_finite() || *v <= 0.0)
            || row.population_thousands == 0
        {
            return Err(out_of_range("population and indices must be > 0".into()));
        }
        if cities.iter().any(|c| c.code == row.city_code) {
            return Err(out_of_range("duplicate city_code".into()));
        }
        let season_curve = curve_names
            .iter()
            .position(|name| *name == row.season_curve)
            .ok_or_else(|| out_of_range(format!("unknown season curve {}", row.season_curve)))?;
        let mut airports = Vec::new();
        for code in row.airport_codes.split_whitespace() {
            let id = *airport_ids
                .get(code)
                .ok_or_else(|| out_of_range(format!("unknown airport {code}")))?;
            if let Some(other) = claimed.insert(id, row.city_code.clone()) {
                return Err(out_of_range(format!("airport {code} already belongs to {other}")));
            }
            airports.push(id);
        }
        if airports.is_empty() {
            return Err(out_of_range("a city needs at least one airport".into()));
        }
        let id = CityId(u32::try_from(index).map_err(|_| out_of_range("too many cities".into()))?);
        cities.push(City {
            id,
            code: row.city_code,
            name: row.name,
            iso_country: row.iso_country,
            region: row.region,
            position: LatLon {
                lat_deg: row.latitude_deg,
                lon_deg: row.longitude_deg,
            },
            population_thousands: row.population_thousands,
            income_index: row.income_index,
            business_index: row.business_index,
            tourism_index: row.tourism_index,
            season_curve,
            airports,
        });
    }
    Ok(cities)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "city_code,name,iso_country,region,latitude_deg,longitude_deg,population_thousands,income_index,business_index,tourism_index,season_curve,airport_codes\n";

    fn airports() -> BTreeMap<String, AirportId> {
        [("AAA", 0), ("BBB", 1), ("CCC", 2)]
            .into_iter()
            .map(|(code, id)| (code.to_string(), AirportId(id)))
            .collect()
    }

    #[test]
    fn parses_multi_airport_cities() {
        let text = format!("{HEADER}XA,Xa,XX,r,1,2,1500,1,1,1,flat,AAA BBB\nXB,Xb,XX,r,3,4,500,1,1,1,flat,CCC\n");
        let cities = parse_cities_csv(&text, &airports(), &["flat".into()]).unwrap();
        assert_eq!(cities[0].airports, vec![AirportId(0), AirportId(1)]);
        assert_eq!(cities[1].population_millions(), 0.5);
    }

    #[test]
    fn rejects_an_airport_in_two_cities() {
        let text = format!("{HEADER}XA,Xa,XX,r,1,2,1500,1,1,1,flat,AAA\nXB,Xb,XX,r,3,4,500,1,1,1,flat,AAA\n");
        assert!(parse_cities_csv(&text, &airports(), &["flat".into()]).is_err());
    }

    #[test]
    fn rejects_unknown_curve() {
        let text = format!("{HEADER}XA,Xa,XX,r,1,2,1500,1,1,1,nope,AAA\n");
        assert!(parse_cities_csv(&text, &airports(), &["flat".into()]).is_err());
    }
}
