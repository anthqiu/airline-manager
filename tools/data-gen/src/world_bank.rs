//! Readers for World Bank indicator downloads (CSV inside the API zip).
//!
//! World Bank data is licensed CC BY 4.0; the README and About screen credit it.

use std::collections::BTreeMap;

/// Reads the latest value per country from an indicator file
/// (`API_<indicator>_DS2_*.csv`).
///
/// # Arguments
/// * `text` - The file contents.
/// * `latest_year` - Values after this year are ignored.
///
/// # Returns
/// The value of the most recent year with data, by ISO 3166-1 alpha-3 code.
/// Aggregates (regions, income groups) are included; callers look up countries.
///
/// # Errors
/// A readable message if the header row is missing or malformed.
pub fn latest_values(text: &str, latest_year: u32) -> Result<BTreeMap<String, f64>, String> {
    let body = skip_preamble(text)?;
    let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(body.as_bytes());
    let headers = reader.headers().map_err(|e| e.to_string())?.clone();
    let code_column = headers
        .iter()
        .position(|h| h == "Country Code")
        .ok_or("world bank: no Country Code column")?;
    let years: Vec<(usize, u32)> = headers
        .iter()
        .enumerate()
        .filter_map(|(i, h)| h.parse::<u32>().ok().map(|y| (i, y)))
        .filter(|&(_, y)| y <= latest_year)
        .collect();
    let mut values = BTreeMap::new();
    for row in reader.records() {
        let row = row.map_err(|e| e.to_string())?;
        let Some(code) = row.get(code_column) else { continue };
        let latest = years
            .iter()
            .rev()
            .find_map(|&(i, _)| row.get(i).and_then(|v| v.parse::<f64>().ok()));
        if let Some(value) = latest {
            values.insert(code.to_string(), value);
        }
    }
    Ok(values)
}

/// Reads the World Bank region of each country from a
/// `Metadata_Country_*.csv` file, as a snake_case key
/// (e.g. `europe_central_asia`). Aggregates have no region and are skipped.
///
/// # Errors
/// A readable message if the file cannot be parsed.
pub fn regions(text: &str) -> Result<BTreeMap<String, String>, String> {
    let text = text.trim_start_matches('\u{feff}');
    let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(text.as_bytes());
    let mut regions = BTreeMap::new();
    for row in reader.records() {
        let row = row.map_err(|e| e.to_string())?;
        let (Some(code), Some(region)) = (row.get(0), row.get(1)) else {
            continue;
        };
        if region.is_empty() {
            continue;
        }
        regions.insert(code.to_string(), region_key(region));
    }
    Ok(regions)
}

/// Turns "Europe & Central Asia" into `europe_central_asia`.
fn region_key(name: &str) -> String {
    let mut key = String::new();
    for word in name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        if !key.is_empty() {
            key.push('_');
        }
        key.push_str(&word.to_ascii_lowercase());
    }
    key
}

/// Drops the "Data Source" / "Last Updated Date" lines before the header.
fn skip_preamble(text: &str) -> Result<&str, String> {
    let at = text
        .find("\"Country Name\"")
        .ok_or("world bank: no \"Country Name\" header row")?;
    Ok(&text[at..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_keys_are_snake_case() {
        assert_eq!(region_key("Europe & Central Asia"), "europe_central_asia");
        assert_eq!(
            region_key("Middle East, North Africa, Afghanistan & Pakistan"),
            "middle_east_north_africa_afghanistan_pakistan"
        );
    }

    #[test]
    fn latest_value_respects_the_year_cap() {
        let text = "\u{feff}\"Data Source\",\"WDI\",\n\n\"Country Name\",\"Country Code\",\"Indicator Name\",\"Indicator Code\",\"2018\",\"2019\",\"2020\",\n\"A\",\"AAA\",\"x\",\"y\",\"1\",\"2\",\"3\",\n\"B\",\"BBB\",\"x\",\"y\",\"5\",\"\",\"\",\n";
        let values = latest_values(text, 2019).unwrap_or_default();
        assert_eq!(values.get("AAA"), Some(&2.0));
        assert_eq!(values.get("BBB"), Some(&5.0));
    }
}
