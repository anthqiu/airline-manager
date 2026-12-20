//! City generation: Natural Earth populated places joined with airports and
//! World Bank country indicators.
//!
//! Each selected airport is assigned to the populated place it most plausibly
//! serves; places without an airport are dropped. The income, business and
//! tourism indices and the season curve are derived with the formulas
//! documented in `tools/data-gen/config.toml`.

use std::collections::{BTreeMap, BTreeSet};

use sim_core::geo::{LatLon, great_circle_km};

use crate::airports::AirportRow;
use crate::config::Config;
use crate::dbf::Table;

/// A Natural Earth populated place.
#[derive(Debug, Clone)]
pub struct Place {
    pub name: String,
    /// Natural Earth ADM0_A3 (ISO 3166-1 alpha-3 for almost every country).
    pub country_a3: String,
    pub position: LatLon,
    pub population: u64,
    pub is_capital: bool,
    pub is_world_city: bool,
    pub is_megacity: bool,
}

/// A generated city row.
#[derive(Debug, Clone)]
pub struct CityRow {
    pub city_code: String,
    pub name: String,
    pub iso_country: String,
    pub region: String,
    pub position: LatLon,
    pub population_thousands: u64,
    pub income_index: f64,
    pub business_index: f64,
    pub tourism_index: f64,
    pub season_curve: &'static str,
    pub airport_codes: Vec<String>,
}

/// Country-level World Bank data, keyed by ISO 3166-1 alpha-3.
pub struct CountryData<'a> {
    /// GDP per capita, PPP, constant international $.
    pub gdp_per_capita: &'a BTreeMap<String, f64>,
    /// International tourist arrivals per year.
    pub arrivals: &'a BTreeMap<String, f64>,
    /// World Bank region key.
    pub regions: &'a BTreeMap<String, String>,
}

/// Reads all populated places from the Natural Earth table.
///
/// # Errors
/// A readable message if a required field is missing or not a number.
pub fn read_places(table: &Table) -> Result<Vec<Place>, String> {
    table
        .records
        .iter()
        .enumerate()
        .map(|(index, r)| {
            let text = |key: &str| {
                r.get(key)
                    .cloned()
                    .ok_or_else(|| format!("populated places record {index}: no {key} field"))
            };
            let number = |key: &str| {
                text(key)?
                    .parse::<f64>()
                    .map_err(|e| format!("populated places record {index}: {key}: {e}"))
            };
            let flag = |key: &str| -> Result<bool, String> { Ok(number(key)? > 0.0) };
            Ok(Place {
                name: text("NAME")?,
                country_a3: text("ADM0_A3")?,
                position: LatLon {
                    lat_deg: number("LATITUDE")?,
                    lon_deg: number("LONGITUDE")?,
                },
                population: number("POP_MAX")?.max(0.0) as u64,
                is_capital: flag("ADM0CAP")?,
                is_world_city: flag("WORLDCITY")?,
                is_megacity: flag("MEGACITY")?,
            })
        })
        .collect()
}

/// Assigns airports to places and derives every city column.
///
/// # Errors
/// A readable message if two cities end up with the same city code.
pub fn build(
    places: &[Place],
    airports: &[AirportRow],
    countries: &CountryData<'_>,
    config: &Config,
) -> Result<Vec<CityRow>, String> {
    // Sum of place populations per country: the denominator of the tourism ratio.
    let mut urban_population: BTreeMap<String, f64> = BTreeMap::new();
    for p in places {
        *urban_population.entry(country_key(p, config)).or_default() += p.population as f64;
    }

    let mut candidates: Vec<usize> = (0..places.len())
        .filter(|&i| places[i].population >= config.min_population)
        .collect();
    // Largest first, so each place is compared with the bigger places kept so far.
    candidates.sort_by(|&a, &b| places[b].population.cmp(&places[a].population).then(a.cmp(&b)));
    let mut kept: Vec<usize> = Vec::with_capacity(candidates.len());
    for i in candidates {
        let absorbed = kept
            .iter()
            .any(|&k| great_circle_km(places[k].position, places[i].position) < config.merge_radius_km);
        if !absorbed {
            kept.push(i);
        }
    }
    let candidates = kept;
    let mut served: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (airport_index, airport) in airports.iter().enumerate() {
        let best = candidates
            .iter()
            .filter_map(|&i| {
                let d = great_circle_km(airport.position, places[i].position);
                (d <= config.airport_radius_km).then(|| {
                    let floor = d.max(config.airport_distance_floor_km);
                    (places[i].population as f64 / (floor * floor), i)
                })
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        if let Some((_, place)) = best {
            served.entry(place).or_default().push(airport_index);
        }
    }

    let mut cities = Vec::with_capacity(served.len());
    let mut codes = BTreeSet::new();
    for (&place_index, airport_indices) in &served {
        let place = &places[place_index];
        // Main airport: large before medium, then the closest to the centre.
        let main = airport_indices
            .iter()
            .copied()
            .min_by(|&a, &b| {
                let key = |i: usize| {
                    (
                        !airports[i].is_large,
                        great_circle_km(airports[i].position, place.position),
                    )
                };
                let (la, da) = key(a);
                let (lb, db) = key(b);
                la.cmp(&lb).then(da.total_cmp(&db)).then(a.cmp(&b))
            })
            .ok_or("internal: a served place has no airport")?;
        let iso_country = airports[main].iso_country.clone();
        let city_code = config
            .metro_codes
            .get(&format!("{}/{}", place.name, iso_country))
            .cloned()
            .unwrap_or_else(|| airports[main].iata_code.clone());
        if !codes.insert(city_code.clone()) {
            return Err(format!("city code {city_code} is used twice ({})", place.name));
        }
        let mut airport_codes: Vec<String> = airport_indices.iter().map(|&i| airports[i].iata_code.clone()).collect();
        airport_codes.sort();

        let country = country_key(place, config);
        let manual = config.country_overrides.get(&country);
        let gdp = manual
            .map(|m| m.gdp_per_capita)
            .or_else(|| countries.gdp_per_capita.get(&country).copied());
        let arrivals = manual
            .map(|m| m.arrivals)
            .or_else(|| countries.arrivals.get(&country).copied());
        let income_index = gdp
            .map_or(config.income_default, |gdp| gdp / config.income_reference)
            .clamp(config.income_min, config.income_max);
        let business_index = business_index(place, income_index, config);
        let arrivals_per_resident = arrivals.and_then(|a| {
            urban_population
                .get(&country)
                .filter(|&&pop| pop > 0.0)
                .map(|pop| a / pop)
        });
        let small_town_hub = airports[main].is_large && place.population < config.resort_max_population;
        let tourism_index = tourism_index(place, arrivals_per_resident, small_town_hub, config);
        let region = manual
            .map(|m| m.region.clone())
            .or_else(|| countries.regions.get(&country).cloned())
            .unwrap_or_else(|| "other".to_string());
        cities.push(CityRow {
            city_code,
            name: place.name.clone(),
            iso_country,
            region,
            position: place.position,
            population_thousands: (place.population + 500) / 1000,
            income_index: round2(income_index),
            business_index: round2(business_index),
            tourism_index: round2(tourism_index),
            season_curve: season_curve(place, tourism_index, config),
            airport_codes,
        });
    }
    cities.sort_by(|a, b| a.city_code.cmp(&b.city_code));
    Ok(cities)
}

fn business_index(place: &Place, income_index: f64, config: &Config) -> f64 {
    let decades = (place.population.max(1) as f64 / 100_000.0).log10();
    let mut score = config.business_base + config.business_per_decade * decades;
    if place.is_capital {
        score += config.business_capital_bonus;
    }
    if place.is_world_city {
        score += config.business_world_city_bonus;
    }
    if place.is_megacity {
        score += config.business_megacity_bonus;
    }
    (score * income_index.sqrt()).clamp(config.business_min, config.business_max)
}

fn tourism_index(place: &Place, arrivals_per_resident: Option<f64>, small_town_hub: bool, config: &Config) -> f64 {
    let mut score = match arrivals_per_resident {
        Some(r) => config.tourism_base + config.tourism_per_decade * (1.0 + config.tourism_scale * r).log10(),
        None => config.tourism_default,
    };
    if place.is_capital {
        score += config.tourism_capital_bonus;
    }
    if small_town_hub {
        score += config.tourism_small_city_large_airport_bonus;
    }
    score.clamp(config.tourism_min, config.tourism_max)
}

/// The World Bank-style country code of a place.
fn country_key(place: &Place, config: &Config) -> String {
    config
        .country_aliases
        .get(&place.country_a3)
        .cloned()
        .unwrap_or_else(|| place.country_a3.clone())
}

/// Picks the season curve from latitude, size and tourism.
fn season_curve(place: &Place, tourism_index: f64, config: &Config) -> &'static str {
    let lat = place.position.lat_deg;
    let abs_lat = lat.abs();
    let north = lat >= 0.0;
    if abs_lat < config.tropics_lat_deg {
        return "tropical";
    }
    let kind = if abs_lat >= config.cold_lat_deg {
        "cold"
    } else if place.population < config.resort_max_population
        && tourism_index >= config.resort_tourism_min
        && abs_lat < config.resort_max_lat_deg
    {
        "resort"
    } else if tourism_index >= config.warm_tourism_min && abs_lat < config.warm_max_lat_deg {
        "warm"
    } else {
        "city"
    };
    match (north, kind) {
        (true, "cold") => "north_cold",
        (true, "resort") => "north_resort",
        (true, "warm") => "north_warm",
        (true, _) => "north_city",
        (false, "cold") => "south_cold",
        (false, "resort") => "south_resort",
        (false, "warm") => "south_warm",
        (false, _) => "south_city",
    }
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// Writes `data/cities.csv` (columns documented in `docs/data-format.md`).
///
/// # Errors
/// A readable message if a row cannot be serialised.
pub fn to_csv(cities: &[CityRow]) -> Result<String, String> {
    let mut writer = csv::Writer::from_writer(Vec::new());
    writer
        .write_record([
            "city_code",
            "name",
            "iso_country",
            "region",
            "latitude_deg",
            "longitude_deg",
            "population_thousands",
            "income_index",
            "business_index",
            "tourism_index",
            "season_curve",
            "airport_codes",
        ])
        .map_err(|e| e.to_string())?;
    for c in cities {
        writer
            .write_record([
                c.city_code.as_str(),
                c.name.as_str(),
                c.iso_country.as_str(),
                c.region.as_str(),
                &format!("{:.3}", c.position.lat_deg),
                &format!("{:.3}", c.position.lon_deg),
                &c.population_thousands.to_string(),
                &format!("{:.2}", c.income_index),
                &format!("{:.2}", c.business_index),
                &format!("{:.2}", c.tourism_index),
                c.season_curve,
                &c.airport_codes.join(" "),
            ])
            .map_err(|e| e.to_string())?;
    }
    let bytes = writer.into_inner().map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}
