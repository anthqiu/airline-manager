//! Generates the global base data `data/airports.csv` and `data/cities.csv`.
//!
//! ```text
//! data-gen --sources <dir> [--config tools/data-gen/config.toml] [--out data]
//! ```
//!
//! The sources directory holds the downloads listed in
//! `tools/data-gen/README.md`: OurAirports `airports.csv` and `runways.csv`, the extracted
//! Natural Earth populated places table, and two World Bank indicator files.
//! The output is sorted and rounded so that running the tool twice on the
//! same sources gives identical files. The game never reads the sources: it
//! embeds the generated CSV files.

mod airports;
mod cities;
mod config;
mod dbf;
mod world_bank;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use config::Config;

const USAGE: &str = "usage: data-gen --sources <dir> [--config <file>] [--out <dir>]";

struct Args {
    sources: PathBuf,
    config: PathBuf,
    out: PathBuf,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut sources = None;
    let mut config = PathBuf::from("tools/data-gen/config.toml");
    let mut out = PathBuf::from("data");
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| format!("missing value for {flag}\n{USAGE}"))?;
        match flag.as_str() {
            "--sources" => sources = Some(PathBuf::from(value)),
            "--config" => config = PathBuf::from(value),
            "--out" => out = PathBuf::from(value),
            _ => return Err(format!("unknown option {flag}\n{USAGE}")),
        }
    }
    let sources = sources.ok_or_else(|| USAGE.to_string())?;
    Ok(Args { sources, config, out })
}

fn read_text(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Finds the one file in `dir` whose name starts with `prefix`.
fn find_file(dir: &Path, prefix: &str) -> Result<PathBuf, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix) && n.ends_with(".csv"))
        })
        .collect();
    found.sort();
    match found.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(format!("{}: no file starting with {prefix}", dir.display())),
        _ => Err(format!("{}: several files start with {prefix}", dir.display())),
    }
}

fn run(args: Args) -> Result<(), String> {
    let config = Config::from_toml(&read_text(&args.config)?)?;
    let src = &args.sources;

    let mut airport_rows = airports::read_ourairports(&read_text(&src.join("airports.csv"))?, &config.airport_types)?;
    airports::add_runways(
        &mut airport_rows,
        &read_text(&src.join("runways.csv"))?,
        config.long_runway_min_ft,
    )?;
    let places_path = src.join("ne").join("ne_10m_populated_places.dbf");
    let places_bytes = std::fs::read(&places_path).map_err(|e| format!("{}: {e}", places_path.display()))?;
    let places = cities::read_places(&dbf::parse(&places_bytes)?, &config)?;

    let gdp_dir = src.join("wb_gdp");
    let arrivals_dir = src.join("wb_arr");
    let gdp = world_bank::latest_values(&read_text(&find_file(&gdp_dir, "API_")?)?, u32::MAX)?;
    let arrivals = world_bank::latest_values(
        &read_text(&find_file(&arrivals_dir, "API_")?)?,
        config.tourism_latest_year,
    )?;
    let regions = world_bank::regions(&read_text(&find_file(&gdp_dir, "Metadata_Country_")?)?)?;

    let generated = cities::build(
        &places,
        &airport_rows,
        &cities::CountryData {
            gdp_per_capita: &gdp,
            arrivals: &arrivals,
            regions: &regions,
        },
        &config,
    )?;

    let airports_out = args.out.join("airports.csv");
    let cities_out = args.out.join("cities.csv");
    std::fs::write(&airports_out, airports::to_csv(&airport_rows)?)
        .map_err(|e| format!("{}: {e}", airports_out.display()))?;
    std::fs::write(&cities_out, cities::to_csv(&generated)?).map_err(|e| format!("{}: {e}", cities_out.display()))?;
    eprintln!(
        "wrote {} airports to {} and {} cities to {}",
        airport_rows.len(),
        airports_out.display(),
        generated.len(),
        cities_out.display()
    );
    Ok(())
}

fn main() -> ExitCode {
    match parse_args(std::env::args().skip(1)).and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
