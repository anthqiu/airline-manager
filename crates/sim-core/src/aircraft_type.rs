//! Aircraft types and the `aircraft_types.csv` loader.
//!
//! Types are real passenger aircraft, keyed by their ICAO type designator;
//! performance and cost figures are game approximations. See `docs/data-format.md` for the columns.

use serde::{Deserialize, Serialize};

use crate::cabin::CabinClass;
use crate::error::DataError;
use crate::ids::AircraftTypeId;

const FILE: &str = "aircraft_types.csv";

/// Fuselage kind, which decides the cabin classes a type can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum Body {
    /// Single aisle: up to three classes (business, premium economy, economy).
    Narrow,
    /// Twin aisle: up to four classes (first, business, premium economy, economy).
    Wide,
}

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
    /// Manufacturer as shown to the player, e.g. `Airbus`; the aircraft
    /// market filters on it.
    pub manufacturer: String,
    /// Family key; types of one family share pilots and spares.
    pub family: String,
    /// Narrow or wide body.
    pub body: Body,
    /// Most seats the cabin can hold (all economy, compact legroom). Also the
    /// exit limit no cabin layout may exceed.
    pub seats_max: u32,
    /// Economy seats per row.
    pub abreast_economy: u32,
    /// Premium economy seats per row.
    pub abreast_premium_economy: u32,
    /// Business seats per row.
    pub abreast_business: u32,
    /// First class seats per row; 0 for narrow bodies, which have no first class.
    pub abreast_first: u32,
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
    /// Market lease rent of a new aircraft. Unit: cents per month.
    pub dry_lease_cents_per_month: i64,
    /// Whether the manufacturer still builds the type: only then can it be
    /// ordered or leased new.
    pub in_production: bool,
    /// Youngest used aircraft of the type on the market. Unit: years, >= 1.
    pub used_min_age_years: u32,
    /// Oldest used aircraft of the type on the market. Unit: years.
    pub used_max_age_years: u32,
}

impl AircraftType {
    /// Seats per row of a cabin class; 0 means the type cannot have the class.
    pub fn abreast(&self, class: CabinClass) -> u32 {
        match class {
            CabinClass::First => self.abreast_first,
            CabinClass::Business => self.abreast_business,
            CabinClass::PremiumEconomy => self.abreast_premium_economy,
            CabinClass::Economy => self.abreast_economy,
        }
    }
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
/// duplicate code, zero speed, range, seats or seats per row, a first class
/// on a narrow body, or a used age range that is empty or starts at 0.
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
        if row.cruise_kmh == 0 || row.range_km == 0 || row.seats_max == 0 || row.mtow_kg == 0 {
            return Err(out_of_range("cruise_kmh, range_km, seats_max and mtow_kg must be > 0"));
        }
        if row.abreast_economy == 0 || row.abreast_premium_economy == 0 || row.abreast_business == 0 {
            return Err(out_of_range(
                "economy, premium economy and business seats per row must be > 0",
            ));
        }
        match (row.body, row.abreast_first) {
            (Body::Narrow, 0) => {}
            (Body::Narrow, _) => return Err(out_of_range("narrow bodies have no first class (abreast_first = 0)")),
            (Body::Wide, 0) => return Err(out_of_range("wide bodies need abreast_first > 0")),
            (Body::Wide, _) => {}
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
pub(crate) mod tests {
    use super::*;

    pub(crate) const HEADER: &str = "type_code,name,manufacturer,family,body,seats_max,abreast_economy,abreast_premium_economy,abreast_business,abreast_first,range_km,cruise_kmh,fuel_kg_per_hour,mtow_kg,min_runway_m,min_turnaround_minutes,maintenance_cents_per_block_hour,list_price_cents,dry_lease_cents_per_month,in_production,used_min_age_years,used_max_age_years\n";

    /// A narrow body like an A320neo, for tests in other modules.
    pub(crate) fn narrowbody() -> AircraftType {
        let text = format!(
            "{HEADER}N,Narrow,Acme,n,narrow,186,6,6,4,0,6000,830,2400,79000,2000,30,90000,10000000000,35000000,true,1,10\n"
        );
        parse_aircraft_types_csv(&text).unwrap().remove(0)
    }

    /// A wide body like a 787-9, for tests in other modules.
    pub(crate) fn widebody() -> AircraftType {
        let text = format!(
            "{HEADER}W,Wide,Acme,w,wide,423,9,7,4,4,14000,900,5400,254000,2800,65,200000,29200000000,105000000,true,1,12\n"
        );
        parse_aircraft_types_csv(&text).unwrap().remove(0)
    }

    #[test]
    fn parses_and_assigns_ids() {
        let text = format!(
            "{HEADER}A,Alpha,Acme,f,narrow,100,4,4,3,0,2000,800,2000,60000,1800,30,80000,100,10,true,1,5\nB,Beta,Acme,f,wide,300,9,7,4,4,2000,800,2000,60000,1800,30,80000,100,10,false,4,20\n"
        );
        let types = parse_aircraft_types_csv(&text).unwrap();
        assert_eq!(types[1].id, AircraftTypeId(1));
        assert_eq!(types[0].abreast(CabinClass::Economy), 4);
        assert_eq!(types[1].body, Body::Wide);
        assert!(!types[1].in_production);
        assert_eq!(types[1].used_max_age_years, 20);
    }

    #[test]
    fn rejects_first_class_on_a_narrow_body() {
        let text =
            format!("{HEADER}A,Alpha,Acme,f,narrow,100,4,4,3,2,2000,800,2000,60000,1800,30,80000,100,10,true,1,5\n");
        assert!(parse_aircraft_types_csv(&text).is_err());
    }
}
