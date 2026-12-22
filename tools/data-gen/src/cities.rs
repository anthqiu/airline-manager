//! City generation: Natural Earth populated places joined with airports and
//! World Bank country indicators.
//!
//! Each selected airport is assigned to the populated place it most plausibly
//! serves; places without an airport are dropped. The income, business and
//! tourism indices and the season curve are derived with the formulas
//! documented in `tools/data-gen/config.toml`.

use std::collections::{BTreeMap, BTreeSet};

use sim_core::geo::{LatLon, great_circle_km};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::airports::AirportRow;
use crate::config::Config;
use crate::dbf::Table;

/// A Natural Earth populated place.
#[derive(Debug, Clone)]
pub struct Place {
    pub name: String,
    /// Every spelling Natural Earth gives, normalised with [`name_key`].
    pub name_keys: BTreeSet<String>,
    /// ISO 3166-1 alpha-2, comparable with the country of an airport.
    pub iso_country: String,
    /// Natural Earth ADM0_A3 (ISO 3166-1 alpha-3 for almost every country).
    pub country_a3: String,
    pub position: LatLon,
    pub population: u64,
    pub is_capital: bool,
    pub is_world_city: bool,
    pub is_megacity: bool,
    /// Airports listed for a place added by `[[extra_places]]`; empty for
    /// the places read from Natural Earth. Such a place serves only these.
    pub fixed_airports: Vec<String>,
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

/// Reads all populated places from the Natural Earth table and appends the
/// configured extra places.
///
/// # Errors
/// A readable message if a required field is missing or not a number.
pub fn read_places(table: &Table, config: &Config) -> Result<Vec<Place>, String> {
    let mut places = table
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
            let country_a3 = text("ADM0_A3")?;
            let mut name_keys = BTreeSet::new();
            for field in ["NAME", "NAMEPAR", "NAMEALT", "NAMEASCII", "NAME_EN"] {
                name_keys.extend(text(field)?.split('|').map(name_key));
            }
            name_keys.remove("");
            Ok(Place {
                name: text("NAME")?,
                name_keys,
                iso_country: match config.place_countries.get(&country_a3) {
                    Some(iso) => iso.clone(),
                    None => text("ISO_A2")?,
                },
                country_a3,
                position: LatLon {
                    lat_deg: number("LATITUDE")?,
                    lon_deg: number("LONGITUDE")?,
                },
                population: number("POP_MAX")?.max(0.0) as u64,
                is_capital: flag("ADM0CAP")?,
                is_world_city: flag("WORLDCITY")?,
                is_megacity: flag("MEGACITY")?,
                fixed_airports: Vec::new(),
            })
        })
        .collect::<Result<Vec<Place>, String>>()?;
    places.extend(config.extra_places.iter().map(|p| Place {
        name: p.name.clone(),
        name_keys: BTreeSet::new(),
        iso_country: p.iso_country.clone(),
        country_a3: p.country_a3.clone(),
        position: LatLon {
            lat_deg: p.latitude_deg,
            lon_deg: p.longitude_deg,
        },
        population: p.population,
        is_capital: false,
        is_world_city: false,
        is_megacity: false,
        fixed_airports: p.airports.clone(),
    }));
    Ok(places)
}

/// Reduces a place name to the lower-case ASCII letters of its base
/// characters, so that "Hakkâri" and "Hakkari" compare equal.
fn name_key(name: &str) -> String {
    name.nfd()
        .filter(|c| !is_combining_mark(*c) && c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The names an airport's municipality may go by: the whole text without
/// its bracketed part, and each part between commas, slashes and brackets
/// ("Bâle / Mulhouse", "Southend-on-Sea, Essex", "Huizhou (Pingtan)").
fn municipality_keys(municipality: &str) -> BTreeSet<String> {
    let whole = municipality.split('(').next().unwrap_or_default();
    std::iter::once(whole)
        .chain(municipality.split([',', '/', '(', ')']))
        .map(name_key)
        // Shorter keys are province codes such as "MI".
        .filter(|key| key.len() > 2)
        .collect()
}

/// Whether `airport` may serve `place` without crossing a border.
fn is_home(airport: &AirportRow, place: &Place, config: &Config) -> bool {
    let country = config
        .airport_country_aliases
        .get(&airport.iso_country)
        .unwrap_or(&airport.iso_country);
    *country == place.iso_country
}

/// Merges places into larger ones nearby.
///
/// # Returns
/// For every Natural Earth place of at least `min_population`, the place it
/// is part of: itself, or a larger place of the same country within
/// `merge_radius_km`.
fn merge_places(places: &[Place], config: &Config) -> BTreeMap<usize, usize> {
    let mut candidates: Vec<usize> = (0..places.len())
        .filter(|&i| places[i].fixed_airports.is_empty() && places[i].population >= config.min_population)
        .collect();
    // Largest first, so each place is compared with the bigger places kept so far.
    candidates.sort_by(|&a, &b| places[b].population.cmp(&places[a].population).then(a.cmp(&b)));
    let mut kept: Vec<usize> = Vec::with_capacity(candidates.len());
    let mut part_of = BTreeMap::new();
    for i in candidates {
        let absorber = kept.iter().copied().find(|&k| {
            places[k].iso_country == places[i].iso_country
                && great_circle_km(places[k].position, places[i].position) < config.merge_radius_km
        });
        if absorber.is_none() {
            kept.push(i);
        }
        part_of.insert(i, absorber.unwrap_or(i));
    }
    part_of
}

/// Finds the place an airport serves; the rules are in the generator's
/// README, "How cities are built".
///
/// # Arguments
/// * `part_of` - Result of [`merge_places`].
///
/// # Errors
/// A readable message if `[airport_cities]` names an unknown place.
fn place_served(
    airport: &AirportRow,
    places: &[Place],
    part_of: &BTreeMap<usize, usize>,
    config: &Config,
) -> Result<Option<usize>, String> {
    if let Some(extra) = places
        .iter()
        .position(|p| p.fixed_airports.contains(&airport.iata_code))
    {
        return Ok(Some(extra));
    }
    if let Some(wanted) = config.airport_cities.get(&airport.iata_code) {
        return part_of
            .iter()
            .find(|&(&i, &whole)| i == whole && format!("{}/{}", places[i].name, places[i].iso_country) == *wanted)
            .map(|(&i, _)| Some(i))
            .ok_or_else(|| format!("airport_cities.{}: no city {wanted}", airport.iata_code));
    }
    let distance = |i: usize| great_circle_km(airport.position, places[i].position);
    let in_reach = |i: &usize| distance(*i) <= config.airport_radius_km;
    let names = municipality_keys(&airport.municipality);
    let is_named = |i: &usize| !places[*i].name_keys.is_disjoint(&names);
    let closest = |a: &usize, b: &usize| distance(*a).total_cmp(&distance(*b)).then(a.cmp(b));
    let strongest = |a: &usize, b: &usize| {
        let pull = |i: usize| {
            let floor = distance(i).max(config.airport_distance_floor_km);
            places[i].population as f64 / (floor * floor)
        };
        pull(*a).total_cmp(&pull(*b)).then(b.cmp(a))
    };

    let near: Vec<usize> = part_of.keys().copied().filter(in_reach).collect();
    let home: Vec<usize> = near
        .iter()
        .copied()
        .filter(|&i| is_home(airport, &places[i], config))
        .collect();
    let is_whole = |i: &usize| part_of[i] == *i;
    if let Some(town) = home.iter().copied().filter(is_named).min_by(closest) {
        return Ok(Some(part_of[&town]));
    }
    if let Some(city) = home.iter().copied().filter(is_whole).max_by(strongest) {
        return Ok(Some(city));
    }
    if !near.iter().any(is_whole) {
        return Ok(None);
    }
    // Only foreign cities are in reach: the airport serves its own small town instead.
    let small: Vec<usize> = (0..places.len())
        .filter(in_reach)
        .filter(|&i| is_home(airport, &places[i], config))
        .filter(|&i| places[i].fixed_airports.is_empty() && places[i].population > 0)
        .collect();
    let town = small
        .iter()
        .copied()
        .filter(is_named)
        .min_by(closest)
        .or_else(|| small.iter().copied().max_by(strongest));
    if town.is_none() {
        eprintln!(
            "note: {} ({}, {}) only has foreign cities in reach and serves none",
            airport.iata_code, airport.municipality, airport.iso_country
        );
    }
    Ok(town)
}

/// Assigns airports to places and derives every city column.
///
/// # Errors
/// A readable message if two cities end up with the same city code or an
/// `[airport_cities]` entry names an unknown place.
pub fn build(
    places: &[Place],
    airports: &[AirportRow],
    countries: &CountryData<'_>,
    config: &Config,
) -> Result<Vec<CityRow>, String> {
    // Sum of place populations per country: the denominator of the tourism ratio.
    let mut urban_population: BTreeMap<String, f64> = BTreeMap::new();
    // Extra places only count in countries without any other place: a town
    // added by hand must not change the indices of the other cities.
    let (extra, listed): (Vec<&Place>, Vec<&Place>) = places.iter().partition(|p| !p.fixed_airports.is_empty());
    for p in listed {
        *urban_population.entry(country_key(p, config)).or_default() += p.population as f64;
    }
    let mut extra_population: BTreeMap<String, f64> = BTreeMap::new();
    for p in extra {
        *extra_population.entry(country_key(p, config)).or_default() += p.population as f64;
    }
    for (country, population) in extra_population {
        urban_population.entry(country).or_insert(population);
    }

    let part_of = merge_places(places, config);
    let mut served: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (airport_index, airport) in airports.iter().enumerate() {
        if let Some(place) = place_served(airport, places, &part_of, config)? {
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
        let iso_country = if is_home(&airports[main], place, config) {
            airports[main].iso_country.clone()
        } else {
            place.iso_country.clone()
        };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn municipalities_match_places_whatever_the_accents_and_extras() {
        assert_eq!(name_key("Hakkâri"), name_key("Hakkari"));
        assert!(municipality_keys("Huizhou (Pingtan)").contains("huizhou"));
        assert!(municipality_keys("Southend-on-Sea, Essex").contains("southendonsea"));
        assert!(municipality_keys("Bâle / Mulhouse").contains("mulhouse"));
        assert!(!municipality_keys("Ferno (VA)").contains("va"));
    }
}
