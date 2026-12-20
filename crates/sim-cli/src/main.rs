//! Headless runner for Airline Manager.
//!
//! At milestone M0 it has one subcommand, `hash`, which runs the prototype
//! simulation and prints the state hash after every turn. CI runs it on every
//! target platform and compares the outputs byte for byte.
//!
//! ```text
//! sim-cli hash [--data <dir>] [--turns <n>]
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use sim_core::airport::parse_airports_csv;
use sim_core::prototype::{PrototypeConfig, run_hash_sequence};

const USAGE: &str = "usage: sim-cli hash [--data <dir>] [--turns <n>]";

/// Parsed command-line options of the `hash` subcommand.
struct HashArgs {
    data_dir: PathBuf,
    turns: u32,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<HashArgs, String> {
    match args.next().as_deref() {
        Some("hash") => {}
        _ => return Err(USAGE.into()),
    }
    let mut parsed = HashArgs {
        data_dir: PathBuf::from("data"),
        turns: 60,
    };
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| format!("missing value for {flag}\n{USAGE}"))?;
        match flag.as_str() {
            "--data" => parsed.data_dir = PathBuf::from(value),
            "--turns" => parsed.turns = value.parse().map_err(|e| format!("--turns: {e}"))?,
            _ => return Err(format!("unknown option {flag}\n{USAGE}")),
        }
    }
    Ok(parsed)
}

fn run(args: HashArgs) -> Result<(), String> {
    let read = |name: &str| {
        let path = args.data_dir.join(name);
        std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
    };
    let airports = parse_airports_csv(&read("airports.csv")?).map_err(|e| e.to_string())?;
    let config = PrototypeConfig::from_toml(&read("prototype.toml")?).map_err(|e| e.to_string())?;
    let hashes = run_hash_sequence(&config, &airports, args.turns).map_err(|e| e.to_string())?;

    // The output format is compared byte for byte across platforms: keep it stable.
    println!("# turn year month passengers profit_cents state_hash");
    for (turn, (summary, hash)) in hashes.iter().enumerate() {
        println!(
            "{} {} {} {} {} {}",
            turn + 1,
            summary.year,
            summary.month,
            summary.passengers,
            summary.profit_cents,
            hash.to_hex()
        );
    }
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
