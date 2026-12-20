//! Airport selection from OurAirports (public domain).

use std::collections::BTreeMap;

use serde::Deserialize;
use sim_core::geo::LatLon;

/// One row of OurAirports `airports.csv` (only the columns used here).
#[derive(Debug, Deserialize)]
struct SourceRow {
    #[serde(rename = "type")]
    kind: String,
    name: String,
    latitude_deg: f64,
    longitude_deg: f64,
    elevation_ft: Option<i32>,
    iso_country: String,
    municipality: String,
    scheduled_service: String,
    icao_code: String,
    iata_code: String,
}

/// A selected airport.
#[derive(Debug, Clone)]
pub struct AirportRow {
    pub iata_code: String,
    pub icao_code: String,
    pub name: String,
    pub municipality: String,
    pub iso_country: String,
    pub position: LatLon,
    pub elevation_ft: Option<i32>,
    /// Whether OurAirports classifies it as `large_airport`.
    pub is_large: bool,
}

/// Keeps airports of the given types with scheduled service and a valid IATA
/// code, sorted by IATA code. When two rows share an IATA code the larger
/// airport wins, then the first row.
///
/// # Errors
/// A readable message if the CSV cannot be parsed.
pub fn read_ourairports(text: &str, types: &[String]) -> Result<Vec<AirportRow>, String> {
    let mut reader = csv::Reader::from_reader(text.as_bytes());
    let mut by_code: BTreeMap<String, AirportRow> = BTreeMap::new();
    for row in reader.deserialize::<SourceRow>() {
        let row = row.map_err(|e| format!("airports.csv: {e}"))?;
        let has_iata = row.iata_code.len() == 3 && row.iata_code.bytes().all(|b| b.is_ascii_uppercase());
        if !has_iata || row.scheduled_service != "yes" || !types.contains(&row.kind) {
            continue;
        }
        let candidate = AirportRow {
            iata_code: row.iata_code.clone(),
            icao_code: if row.icao_code.len() == 4 {
                row.icao_code
            } else {
                String::new()
            },
            name: row.name,
            municipality: row.municipality,
            iso_country: row.iso_country,
            position: LatLon {
                lat_deg: row.latitude_deg,
                lon_deg: row.longitude_deg,
            },
            elevation_ft: row.elevation_ft,
            is_large: row.kind == "large_airport",
        };
        match by_code.get(&row.iata_code) {
            Some(existing) if existing.is_large || !candidate.is_large => {
                eprintln!("note: duplicate IATA code {}, keeping {}", row.iata_code, existing.name);
            }
            _ => {
                by_code.insert(row.iata_code, candidate);
            }
        }
    }
    Ok(by_code.into_values().collect())
}

/// Writes `data/airports.csv` (columns documented in `docs/data-format.md`).
///
/// # Errors
/// A readable message if a row cannot be serialised.
pub fn to_csv(airports: &[AirportRow]) -> Result<String, String> {
    let mut writer = csv::Writer::from_writer(Vec::new());
    writer
        .write_record([
            "iata_code",
            "icao_code",
            "name",
            "municipality",
            "iso_country",
            "latitude_deg",
            "longitude_deg",
            "elevation_ft",
            "size",
        ])
        .map_err(|e| e.to_string())?;
    for a in airports {
        writer
            .write_record([
                a.iata_code.as_str(),
                a.icao_code.as_str(),
                a.name.as_str(),
                a.municipality.as_str(),
                a.iso_country.as_str(),
                &format!("{:.6}", a.position.lat_deg),
                &format!("{:.6}", a.position.lon_deg),
                &a.elevation_ft.map(|e| e.to_string()).unwrap_or_default(),
                if a.is_large { "large" } else { "medium" },
            ])
            .map_err(|e| e.to_string())?;
    }
    let bytes = writer.into_inner().map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}
