//! Headless runner for Airline Manager.
//!
//! ```text
//! sim-cli run  [--scenario <name>] [--turns <n>] [--seed <n>] [--csv <file>] [--routes-csv <file>] [--check]
//! sim-cli hash [--data <dir>] [--turns <n>]
//! ```
//!
//! * `run` plays a scenario from the embedded base data, prints one line per
//!   turn (with the world state hash) and can write per-turn airline and route
//!   metrics as CSV. `--check` fails the run when the results fall outside the
//!   plausibility ranges in [`checks`]. CI compares the printed lines across
//!   platforms byte for byte.
//! * `hash` runs the M0 prototype simulation from data files on disk.

mod checks;
mod embedded;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use sim_core::airport::parse_airports_csv;
use sim_core::game_data::GameData;
use sim_core::prototype::{PrototypeConfig, run_hash_sequence};
use sim_core::report::TurnReport;
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::turn::advance_month;

const USAGE: &str = "usage:
  sim-cli run  [--scenario <name>] [--turns <n>] [--seed <n>] [--csv <file>] [--routes-csv <file>] [--check]
  sim-cli hash [--data <dir>] [--turns <n>]";

/// Options of the `run` subcommand.
struct RunArgs {
    scenario: String,
    turns: u32,
    seed: Option<u64>,
    csv: Option<PathBuf>,
    routes_csv: Option<PathBuf>,
    check: bool,
}

/// Options of the `hash` subcommand.
struct HashArgs {
    data_dir: PathBuf,
    turns: u32,
}

enum Args {
    Run(RunArgs),
    Hash(HashArgs),
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let subcommand = args.next();
    let mut run = RunArgs {
        scenario: "m1_europe".into(),
        turns: 60,
        seed: None,
        csv: None,
        routes_csv: None,
        check: false,
    };
    let mut hash = HashArgs {
        data_dir: PathBuf::from("data"),
        turns: 60,
    };
    let is_run = match subcommand.as_deref() {
        Some("run") => true,
        Some("hash") => false,
        _ => return Err(USAGE.into()),
    };
    while let Some(flag) = args.next() {
        if is_run && flag == "--check" {
            run.check = true;
            continue;
        }
        let value = args
            .next()
            .ok_or_else(|| format!("missing value for {flag}\n{USAGE}"))?;
        let turns = || value.parse::<u32>().map_err(|e| format!("--turns: {e}"));
        match (is_run, flag.as_str()) {
            (true, "--scenario") => run.scenario = value,
            (true, "--turns") => run.turns = turns()?,
            (true, "--seed") => run.seed = Some(value.parse().map_err(|e| format!("--seed: {e}"))?),
            (true, "--csv") => run.csv = Some(PathBuf::from(value)),
            (true, "--routes-csv") => run.routes_csv = Some(PathBuf::from(value)),
            (false, "--data") => hash.data_dir = PathBuf::from(value),
            (false, "--turns") => hash.turns = turns()?,
            _ => return Err(format!("unknown option {flag}\n{USAGE}")),
        }
    }
    Ok(if is_run { Args::Run(run) } else { Args::Hash(hash) })
}

/// Formats cents as whole currency units with thousands separators.
fn money(cents: i64) -> String {
    let units = cents / 100;
    let digits = units.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if units < 0 { format!("-{out}") } else { out }
}

fn percent(bp: i64) -> String {
    format!("{}.{}%", bp / 100, (bp % 100).abs() / 10)
}

fn run(args: RunArgs) -> Result<(), String> {
    let data = GameData::load(&embedded::BASE_DATA).map_err(|e| e.to_string())?;
    let (file, text) = embedded::scenario(&args.scenario).ok_or_else(|| {
        let names: Vec<&str> = embedded::SCENARIOS.iter().map(|(f, _)| *f).collect();
        format!("unknown scenario {}; embedded: {}", args.scenario, names.join(", "))
    })?;
    let scenario = Scenario::from_toml(file, text).map_err(|e| e.to_string())?;
    let mut world = scenario
        .build_world(&data, args.seed.unwrap_or(scenario.seed))
        .map_err(|e| e.to_string())?;

    // The line format is compared byte for byte across platforms: keep it stable.
    println!("# {} (seed {})", scenario.name, world.seed);
    println!("# turn date passengers load_factor revenue profit cash utilization_min service brand state_hash");
    let mut reports = Vec::with_capacity(args.turns as usize);
    for turn in 1..=args.turns {
        let commands = scenario.commands_for_turn(&world, &data).map_err(|e| e.to_string())?;
        let report = advance_month(&mut world, &data, &commands);
        let a = report
            .airlines
            .get(PLAYER.index())
            .ok_or("the scenario has no player airline")?;
        println!(
            "{turn} {} {} {} {} {} {} {} {} {} {}",
            report.date,
            a.passengers,
            percent(i64::from(a.load_factor_bp)),
            money(a.ledger.revenue()),
            money(a.ledger.profit()),
            money(a.cash_cents),
            a.utilization_minutes_per_day,
            a.service_score,
            a.brand_score,
            world.state_hash().to_hex()
        );
        reports.push(report);
    }

    if let Some(path) = &args.csv {
        write_file(path, &airline_csv(&reports))?;
    }
    if let Some(path) = &args.routes_csv {
        write_file(path, &route_csv(&reports, &data))?;
    }

    let (metrics, failures) = checks::check_run(&reports);
    eprintln!("# run metrics:");
    for (name, value) in &metrics {
        eprintln!("#   {name} = {value}");
    }
    if args.check && !failures.is_empty() {
        let mut message = String::from("plausibility checks failed:");
        for f in &failures {
            let _ = write!(message, "\n  {}: {} (expected {})", f.metric, f.value, f.expected);
        }
        return Err(message);
    }
    Ok(())
}

fn write_file(path: &PathBuf, contents: &str) -> Result<(), String> {
    std::fs::write(path, contents).map_err(|e| format!("{}: {e}", path.display()))
}

/// Per-turn player airline metrics as CSV (money in cents).
fn airline_csv(reports: &[TurnReport]) -> String {
    let mut out = String::from(
        "year,month,passengers,departures,seat_km,passenger_km,load_factor_bp,ticket_revenue_cents,\
         ancillary_revenue_cents,fuel_cents,airport_fees_cents,navigation_cents,handling_cents,crew_cents,\
         maintenance_cents,service_cents,distribution_cents,compensation_cents,aircraft_rent_cents,\
         depreciation_cents,overhead_cents,marketing_cents,lease_penalty_cents,interest_cents,profit_cents,\
         cash_cents,debt_cents,denied_boardings,active_aircraft,utilization_minutes_per_day,service_score,\
         brand_score,business_index,fuel_index\n",
    );
    for r in reports {
        let Some(a) = r.airlines.get(PLAYER.index()) else {
            continue;
        };
        let l = &a.ledger;
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            r.date.year,
            r.date.month,
            a.passengers,
            a.departures,
            a.seat_km,
            a.passenger_km,
            a.load_factor_bp,
            l.ticket_revenue_cents,
            l.ancillary_revenue_cents,
            l.fuel_cents,
            l.airport_fees_cents,
            l.navigation_cents,
            l.handling_cents,
            l.crew_cents,
            l.maintenance_cents,
            l.service_cents,
            l.distribution_cents,
            l.compensation_cents,
            l.aircraft_rent_cents,
            l.depreciation_cents,
            l.overhead_cents,
            l.marketing_cents,
            l.lease_penalty_cents,
            l.interest_cents,
            l.profit(),
            a.cash_cents,
            a.debt_cents,
            a.denied_boardings,
            a.active_aircraft,
            a.utilization_minutes_per_day,
            a.service_score,
            a.brand_score,
            r.business_index,
            r.fuel_index
        );
    }
    out
}

/// Per-turn, per-route-direction metrics as CSV (money in cents).
fn route_csv(reports: &[TurnReport], data: &GameData) -> String {
    let mut out = String::from(
        "year,month,route,from,to,aircraft_type,departures,seats,market_demand,route_demand,sold,boarded,\
         denied,load_factor_bp,ticket_revenue_cents,route_profit_cents\n",
    );
    for r in reports {
        for route in &r.routes {
            let ends = [route.origin, route.destination];
            for (i, d) in route.directions.iter().enumerate() {
                let seats_flown = u64::from(d.departures) * u64::from(d.seats);
                let load_factor_bp = (u64::from(d.settlement.boarded) * 10000)
                    .checked_div(seats_flown)
                    .unwrap_or(0);
                let _ = writeln!(
                    out,
                    "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                    r.date.year,
                    r.date.month,
                    route.route.0,
                    data.airport(ends[i]).iata_code,
                    data.airport(ends[1 - i]).iata_code,
                    data.aircraft_type(route.aircraft_type).type_code,
                    d.departures,
                    d.seats,
                    d.market_demand,
                    d.route_demand,
                    d.settlement.sold_total(),
                    d.settlement.boarded,
                    d.settlement.denied,
                    load_factor_bp,
                    d.settlement.ticket_revenue_cents,
                    // Route profit covers both directions; write it on the outbound row only.
                    if i == 0 { route.ledger.profit() } else { 0 }
                );
            }
        }
    }
    out
}

fn hash(args: HashArgs) -> Result<(), String> {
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
    let result = parse_args(std::env::args().skip(1)).and_then(|args| match args {
        Args::Run(args) => run(args),
        Args::Hash(args) => hash(args),
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
