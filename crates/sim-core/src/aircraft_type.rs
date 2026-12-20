//! Aircraft types and the `aircraft_types.csv` loader.
//!
//! Types are real passenger aircraft, keyed by their ICAO type designator;
//! performance and cost figures are game approximations. See `docs/data-format.md` for the columns.

use serde::Deserialize;

use crate::error::DataError;
use crate::ids::AircraftTypeId;

const FILE: &str = "aircraft_types.csv";

/// An aircraft type from the base data.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AircraftType {
    /// Dense ID; equals the type's index in the loaded list.
    #[serde(skip, default = "default_type_id")]
    pub id: AircraftTypeId,
    /// Short key used by other data files, e.g. `A20N`.
    pub type_code: String,
    /// Display name.
    pub name: String,
    /// Family key; types of one family share pilots and spares.
    pub family: String,
    /// Most seats the cabin can hold (all economy, tight pitch).
    pub seats_max: u32,
    /// Seats in the standard single-class layout used in M1.
    pub seats_standard: u32,
    /// Maximum range with a full load. Unit: km.
    pub range_km: u32,
    /// Cruise speed. Unit: km/h.
    pub cruise_kmh: u32,
    /// Average fuel burn per block hour. Unit: kg/h.
    pub fuel_kg_per_hour: u32,
    /// Maximum take-off weight, which landing and navigation fees scale with. Unit: kg.
    pub mtow_kg: u32,
    /// Shortest runway the type can use. Unit: m.
    pub min_runway_m: u32,
    /// Shortest turnaround between two legs. Unit: minutes.
    pub min_turnaround_minutes: u32,
    /// Line and base maintenance cost per block hour. Unit: cents.
    pub maintenance_cents_per_block_hour: i64,
    /// New-aircraft list price. Unit: cents.
    pub list_price_cents: i64,
    /// Market dry-lease rent of a new aircraft. Unit: cents per month.
    pub dry_lease_cents_per_month: i64,
    /// Whether the manufacturer still builds the type: only then can it be
    /// ordered or leased new.
    pub in_production: bool,
    /// Youngest used aircraft of the type on the market. Unit: years, >= 1.
    pub used_min_age_years: u32,
    /// Oldest used aircraft of the type on the market. Unit: years.
    pub used_max_age_years: u32,
}

fn default_type_id() -> AircraftTypeId {
    AircraftTypeId(0)
}

/// Parses the contents of `aircraft_types.csv`.
///
/// # Returns
/// Types in file order, with IDs assigned from 0.
///
/// # Errors
/// [`DataError::Csv`] for malformed rows and [`DataError::OutOfRange`] for a
/// duplicate code, zero speed, range or seats, seats above `seats_max`, or
/// a used age range that is empty or starts at 0.
pub fn parse_aircraft_types_csv(csv_text: &str) -> Result<Vec<AircraftType>, DataError> {
    let mut reader = csv::Reader::from_reader(csv_text.as_bytes());
    let mut types: Vec<AircraftType> = Vec::new();
    for (index, row) in reader.deserialize::<AircraftType>().enumerate() {
        let mut row = row.map_err(|source| DataError::Csv { file: FILE, source })?;
        let out_of_range = |reason: &str| DataError::OutOfRange {
            file: FILE,
            field: format!("row {} ({})", index + 2, row.type_code),
            reason: reason.into(),
        };
        if row.cruise_kmh == 0 || row.range_km == 0 || row.seats_standard == 0 || row.mtow_kg == 0 {
            return Err(out_of_range(
                "cruise_kmh, range_km, seats_standard and mtow_kg must be > 0",
            ));
        }
        if row.seats_standard > row.seats_max {
            return Err(out_of_range("seats_standard must not exceed seats_max"));
        }
        if row.list_price_cents <= 0 || row.dry_lease_cents_per_month <= 0 || row.maintenance_cents_per_block_hour < 0 {
            return Err(out_of_range("prices and rents must be > 0, maintenance >= 0"));
        }
        if row.used_min_age_years == 0 || row.used_min_age_years > row.used_max_age_years {
            return Err(out_of_range(
                "used ages must satisfy 1 <= used_min_age_years <= used_max_age_years",
            ));
        }
        if types.iter().any(|t| t.type_code == row.type_code) {
            return Err(out_of_range("duplicate type_code"));
        }
        row.id = AircraftTypeId(u32::try_from(index).map_err(|_| out_of_range("too many types"))?);
        types.push(row);
    }
    Ok(types)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "type_code,name,family,seats_max,seats_standard,range_km,cruise_kmh,fuel_kg_per_hour,mtow_kg,min_runway_m,min_turnaround_minutes,maintenance_cents_per_block_hour,list_price_cents,dry_lease_cents_per_month,in_production,used_min_age_years,used_max_age_years\n";

    #[test]
    fn parses_and_assigns_ids() {
        let text = format!(
            "{HEADER}A,Alpha,f,100,90,2000,800,2000,60000,1800,30,80000,100,10,true,1,5\nB,Beta,f,100,90,2000,800,2000,60000,1800,30,80000,100,10,false,4,20\n"
        );
        let types = parse_aircraft_types_csv(&text).unwrap();
        assert_eq!(types[1].id, AircraftTypeId(1));
        assert_eq!(types[0].seats_standard, 90);
        assert!(!types[1].in_production);
        assert_eq!(types[1].used_max_age_years, 20);
    }

    #[test]
    fn rejects_more_seats_than_fit() {
        let text = format!("{HEADER}A,Alpha,f,100,120,2000,800,2000,60000,1800,30,80000,100,10,true,1,5\n");
        assert!(parse_aircraft_types_csv(&text).is_err());
    }
}
