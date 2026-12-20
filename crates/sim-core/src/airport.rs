//! Airports and the `airports.csv` loader.
//!
//! See `docs/data-format.md` for the column definitions.

use serde::Deserialize;

use crate::error::DataError;
use crate::geo::LatLon;
use crate::ids::AirportId;

/// Size class of an airport, from the OurAirports airport type.
///
/// Used by the map to size airport dots and to decide which codes to label
/// first; it does not affect demand or capacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum AirportSize {
    /// A major airport (OurAirports `large_airport`).
    Large,
    /// A regional airport with scheduled service (OurAirports `medium_airport`).
    Medium,
}

/// An airport from the base data.
#[derive(Debug, Clone, PartialEq)]
pub struct Airport {
    /// Dense ID; equals the airport's index in the loaded list.
    pub id: AirportId,
    /// Three-letter IATA code, the airport's key in data files.
    pub iata_code: String,
    /// Four-letter ICAO code; may be empty.
    pub icao_code: String,
    /// Display name.
    pub name: String,
    /// City or town served; may be empty.
    pub municipality: String,
    /// ISO 3166-1 alpha-2 country code.
    pub iso_country: String,
    /// Location of the airport reference point.
    pub position: LatLon,
    /// Field elevation in feet, if known.
    pub elevation_ft: Option<i32>,
    /// Size class.
    pub size: AirportSize,
    /// Longest open runway, if known. Unit: feet.
    pub longest_runway_ft: Option<u32>,
    /// Open runways of at least 6,000 ft (the data generator's threshold).
    pub long_runway_count: u32,
}

#[derive(Deserialize)]
struct AirportRow {
    iata_code: String,
    icao_code: String,
    name: String,
    municipality: String,
    iso_country: String,
    latitude_deg: f64,
    longitude_deg: f64,
    elevation_ft: Option<i32>,
    size: AirportSize,
    longest_runway_ft: Option<u32>,
    long_runway_count: u32,
}

/// Parses the contents of `airports.csv`.
///
/// # Arguments
/// * `csv_text` - The whole file as UTF-8 text, including the header row.
///
/// # Returns
/// Airports in file order, with IDs assigned from 0.
///
/// # Errors
/// [`DataError::Csv`] for malformed rows and [`DataError::OutOfRange`] for
/// coordinates outside ±90° latitude or ±180° longitude.
pub fn parse_airports_csv(csv_text: &str) -> Result<Vec<Airport>, DataError> {
    const FILE: &str = "airports.csv";
    let mut reader = csv::Reader::from_reader(csv_text.as_bytes());
    let mut airports = Vec::new();
    for (index, row) in reader.deserialize::<AirportRow>().enumerate() {
        let row = row.map_err(|source| DataError::Csv { file: FILE, source })?;
        if !(-90.0..=90.0).contains(&row.latitude_deg) || !(-180.0..=180.0).contains(&row.longitude_deg) {
            return Err(DataError::OutOfRange {
                file: FILE,
                field: format!("row {} ({})", index + 2, row.iata_code),
                reason: "latitude must be within ±90 and longitude within ±180".into(),
            });
        }
        let id = u32::try_from(index).map_err(|_| DataError::OutOfRange {
            file: FILE,
            field: "row count".into(),
            reason: "too many airports".into(),
        })?;
        airports.push(Airport {
            id: AirportId(id),
            iata_code: row.iata_code,
            icao_code: row.icao_code,
            name: row.name,
            municipality: row.municipality,
            iso_country: row.iso_country,
            position: LatLon {
                lat_deg: row.latitude_deg,
                lon_deg: row.longitude_deg,
            },
            elevation_ft: row.elevation_ft,
            size: row.size,
            longest_runway_ft: row.longest_runway_ft,
            long_runway_count: row.long_runway_count,
        });
    }
    Ok(airports)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "iata_code,icao_code,name,municipality,iso_country,latitude_deg,longitude_deg,elevation_ft,size,longest_runway_ft,long_runway_count\n";

    #[test]
    fn parses_rows_and_assigns_dense_ids() {
        let text = format!(
            "{HEADER}AAA,XAAA,\"Alpha, Intl\",Alpha,XA,10.5,20.25,100,large,12000,2\nBBB,,Beta,,XB,-1,-2,,medium,,0\n"
        );
        let airports = parse_airports_csv(&text).unwrap();
        assert_eq!(airports.len(), 2);
        assert_eq!(airports[0].name, "Alpha, Intl");
        assert_eq!(airports[1].id, AirportId(1));
        assert_eq!(airports[1].elevation_ft, None);
        assert_eq!(airports[0].size, AirportSize::Large);
        assert_eq!(airports[1].size, AirportSize::Medium);
        assert_eq!(airports[0].longest_runway_ft, Some(12000));
        assert_eq!(airports[1].longest_runway_ft, None);
    }

    #[test]
    fn rejects_bad_latitude() {
        let text = format!("{HEADER}AAA,,A,,XA,91,0,0,large,,0\n");
        assert!(matches!(parse_airports_csv(&text), Err(DataError::OutOfRange { .. })));
    }
}
