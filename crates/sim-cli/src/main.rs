//! Headless runner for Airline Manager.
//!
//! ```text
//! sim-cli run [--scenario <name>] [--turns <n>] [--seed <n>] [--ai <n>] [--vps <skill>] [--csv <file>] [--routes-csv <file>] [--check]
//! sim-cli economics [<type_code>]
//! ```
//!
//! `run` plays a scenario from the embedded base data, with the scenario's
//! AI airlines or `--ai <n>` of them (0-20), prints one line per
//! turn (with the world state hash) and can write per-turn airline and route
//! metrics as CSV. `--check` fails the run when the results fall outside the
//! plausibility ranges in [`checks`]. CI compares the printed lines across
//! platforms byte for byte.
//!
//! `economics` prints each aircraft type's monthly margin at 70% and 100%
//! load factor when it flies as much as the curfew allows (see
//! [`sim_core::economics`]), for balance tuning.

mod checks;
mod embedded;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use sim_ai::{AiConfig, RivalAi, found_rivals};
use sim_core::command::{Command, apply};
use sim_core::game_data::GameData;
use sim_core::report::TurnReport;
use sim_core::scenario::{PLAYER, Scenario};
use sim_core::turn::{AiTurn, advance_month_with_ai};
use sim_core::vp::{VpPlan, VpRole};

const USAGE: &str = "usage:
  sim-cli run [--scenario <name>] [--turns <n>] [--seed <n>] [--ai <n>] [--csv <file>] [--routes-csv <file>] [--check]
  sim-cli economics [<type_code>]";

/// Options of the `run` subcommand.
struct RunArgs {
    scenario: String,
    turns: u32,
    seed: Option<u64>,
    ai: Option<u8>,
    /// Hire every VP at this skill for the player (salary plan).
    vps: Option<u8>,
    csv: Option<PathBuf>,
    routes_csv: Option<PathBuf>,
    check: bool,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<RunArgs, String> {
    if args.next().as_deref() != Some("run") {
        return Err(USAGE.into());
    }
    let mut run = RunArgs {
        scenario: "us_east_hubs".into(),
        turns: 60,
        seed: None,
        ai: None,
        vps: None,
        csv: None,
        routes_csv: None,
        check: false,
    };
    while let Some(flag) = args.next() {
        if flag == "--check" {
            run.check = true;
            continue;
        }
        let value = args
            .next()
            .ok_or_else(|| format!("missing value for {flag}\n{USAGE}"))?;
        match flag.as_str() {
            "--scenario" => run.scenario = value,
            "--turns" => run.turns = value.parse().map_err(|e| format!("--turns: {e}"))?,
            "--seed" => run.seed = Some(value.parse().map_err(|e| format!("--seed: {e}"))?),
            "--ai" => run.ai = Some(value.parse().map_err(|e| format!("--ai: {e}"))?),
            "--vps" => run.vps = Some(value.parse().map_err(|e| format!("--vps: {e}"))?),
            "--csv" => run.csv = Some(PathBuf::from(value)),
            "--routes-csv" => run.routes_csv = Some(PathBuf::from(value)),
            _ => return Err(format!("unknown option {flag}\n{USAGE}")),
        }
    }
    Ok(run)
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
    let ai = RivalAi::new(AiConfig::from_toml(embedded::AI_PROFILES, &data).map_err(|e| e.to_string())?);
    found_rivals(&mut world, &data, ai.config(), args.ai.unwrap_or(scenario.ai_airlines));
    if let Some(skill) = args.vps {
        for role in VpRole::ALL {
            let hire = Command::HireVp {
                airline: PLAYER,
                role,
                skill,
                plan: VpPlan::Salary,
            };
            apply(&mut world, &data, &hire).map_err(|e| e.to_string())?;
        }
    }

    // The line format is compared byte for byte across platforms: keep it stable.
    println!("# {} (seed {})", scenario.name, world.seed);
    println!("# turn date passengers load_factor revenue profit cash utilization_min service brand state_hash");
    let mut reports = Vec::with_capacity(args.turns as usize);
    for turn in 1..=args.turns {
        let commands = scenario.commands_for_turn(&world, &data).map_err(|e| e.to_string())?;
        let turn_ai = AiTurn {
            ai: &ai,
            last_report: reports.last(),
        };
        let report = advance_month_with_ai(&mut world, &data, &commands, turn_ai, &mut |_| {});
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

    print_ai_summary(&world, &data, &reports);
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

/// Prints each AI airline's network, fleet and last-year margin to stderr.
fn print_ai_summary(world: &sim_core::world::World, data: &GameData, reports: &[TurnReport]) {
    let ais: Vec<_> = world.airlines.iter().filter(|a| a.is_ai()).collect();
    if ais.is_empty() {
        return;
    }
    let last_year = &reports[reports.len().saturating_sub(12)..];
    eprintln!("# AI airlines: name profile hub routes aircraft last-year margin, load factor, state");
    for a in ais {
        let mut ledger = sim_core::finance::Ledger::default();
        let (mut seat_km, mut passenger_km) = (0u64, 0u64);
        for r in last_year.iter().filter_map(|r| r.airlines.get(a.id.index())) {
            ledger.add(&r.ledger);
            seat_km += r.seat_km;
            passenger_km += r.passenger_km;
        }
        let margin_bp = (ledger.profit() * 10000).checked_div(ledger.revenue()).unwrap_or(0);
        let lf_bp = (passenger_km * 10000).checked_div(seat_km).unwrap_or(0);
        let state = if a.dissolved {
            "dissolved"
        } else if a.sale.is_some() {
            "for sale"
        } else if a.bankrupt {
            "bankrupt"
        } else {
            "flying"
        };
        eprintln!(
            "#   {:<22} {:<12} {} {:>3} {:>3} {:>7} {:>6} {state}",
            a.name,
            a.ai_profile.as_deref().unwrap_or(""),
            data.airport(a.home_base).iata_code,
            world.open_routes(a.id).count(),
            world
                .aircraft
                .iter()
                .filter(|x| x.airline == a.id && x.is_in_fleet())
                .count(),
            percent(margin_bp),
            percent(lf_bp as i64),
        );
    }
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
         brand_score,business_index,fuel_index,modification_cents,checks_cents,disruption_cents,\
         flights_scheduled,flights_on_time,flights_cancelled,technical_failures,spare_swaps\n",
    );
    for r in reports {
        let Some(a) = r.airlines.get(PLAYER.index()) else {
            continue;
        };
        let l = &a.ledger;
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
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
            r.fuel_index,
            l.modification_cents,
            l.checks_cents,
            l.disruption_cents,
            a.flights_scheduled,
            a.flights_on_time,
            a.flights_cancelled,
            a.technical_failures,
            a.spare_swaps
        );
    }
    out
}

/// Per-turn, per-route-market metrics as CSV (money in cents). A route with
/// stops serves several markets in each direction; each gets a row.
fn route_csv(reports: &[TurnReport], data: &GameData) -> String {
    let mut out = String::from(
        "year,month,route,stops,from,to,departures,market_demand,route_demand,economy_sold,boarded,\
         denied,ticket_revenue_cents,route_profit_cents\n",
    );
    for r in reports {
        for route in &r.routes {
            let stops: Vec<&str> = route
                .stops
                .iter()
                .map(|&s| data.airport(s).iata_code.as_str())
                .collect();
            for (i, m) in route.markets.iter().enumerate() {
                let _ = writeln!(
                    out,
                    "{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                    r.date.year,
                    r.date.month,
                    route.route.0,
                    stops.join("-"),
                    stops[usize::from(m.from_stop)],
                    stops[usize::from(m.to_stop)],
                    m.departures,
                    m.market_demand,
                    m.route_demand,
                    m.economy.sold_total(),
                    m.boarded(),
                    m.economy.denied,
                    m.ticket_revenue_cents(),
                    // Route profit covers every market; write it on the first row only.
                    if i == 0 { route.ledger.profit() } else { 0 }
                );
            }
        }
    }
    out
}

/// Prints the margin table of the `economics` subcommand, or with a type
/// code, that type's leased ledger by category at 70% and 100%.
fn economics(detail: Option<&str>) -> Result<(), String> {
    use sim_core::cabin::reference_layout;
    use sim_core::economics::{
        FleetEntry, Holding, TYPICAL_YIELD_SHARE, fleet_month, margin, round_trips_per_week, scenario_fleet,
        typical_stage_km,
    };
    use sim_core::ids::ServicePresetId;
    let data = GameData::load(&embedded::BASE_DATA).map_err(|e| e.to_string())?;
    let rules = &data.rules;
    let pct = |m: f64| format!("{:>6.1}%", m * 100.0);
    if let Some(code) = detail {
        let t = data
            .aircraft_types
            .iter()
            .find(|t| t.type_code == code)
            .ok_or_else(|| format!("unknown aircraft type {code}"))?;
        let entry = FleetEntry {
            aircraft_type: t,
            cabin: reference_layout(t, rules),
            count: 1,
            age_months: if t.in_production { 0 } else { t.used_min_age_years * 12 },
            holding: Holding::Leased,
            stage_km: typical_stage_km(t),
            preset: ServicePresetId::STANDARD,
        };
        for lf in [0.7, 1.0] {
            let l = fleet_month(&[entry], lf, TYPICAL_YIELD_SHARE, rules);
            let share = |c: i64| pct(c as f64 / l.revenue().max(1) as f64);
            println!(
                "# load factor {lf}: revenue {} margin {}",
                money(l.revenue()),
                pct(margin(&l))
            );
            for (name, c) in [
                ("fuel", l.fuel_cents),
                ("airport_fees", l.airport_fees_cents),
                ("navigation", l.navigation_cents),
                ("handling", l.handling_cents),
                ("crew", l.crew_cents),
                ("maintenance", l.maintenance_cents),
                ("service", l.service_cents),
                ("distribution", l.distribution_cents),
                ("aircraft_rent", l.aircraft_rent_cents),
                ("overhead", l.overhead_cents),
            ] {
                println!("{name:<14} {:>14} {}", money(c), share(c));
            }
        }
        return Ok(());
    }
    println!(
        "# type  stage_km trips/wk  lease70 lease100   own70  own100  (one aircraft, its family, no airline overhead)"
    );
    for t in &data.aircraft_types {
        let stage_km = typical_stage_km(t);
        let age_months = if t.in_production { 0 } else { t.used_min_age_years * 12 };
        let entry = |holding| FleetEntry {
            aircraft_type: t,
            cabin: reference_layout(t, rules),
            count: 1,
            age_months,
            holding,
            stage_km,
            preset: ServicePresetId::STANDARD,
        };
        let row = |holding, lf| {
            let mut ledger = fleet_month(&[entry(holding)], lf, TYPICAL_YIELD_SHARE, rules);
            ledger.overhead_cents -= rules.costs.overhead_cents_per_month;
            margin(&ledger)
        };
        println!(
            "{:<6} {:>8} {:>8} {} {} {} {}",
            t.type_code,
            stage_km,
            round_trips_per_week(t, stage_km, rules),
            pct(row(Holding::Leased, 0.7)),
            pct(row(Holding::Leased, 1.0)),
            pct(row(Holding::Owned, 0.7)),
            pct(row(Holding::Owned, 1.0)),
        );
    }
    for (file, text) in embedded::SCENARIOS {
        let scenario = Scenario::from_toml(file, text).map_err(|e| e.to_string())?;
        if scenario.fleet.is_empty() {
            // The player picks the first aircraft: there is no fleet to rate.
            continue;
        }
        for (label, holding) in [
            ("as given", None),
            ("all leased", Some(Holding::Leased)),
            ("all owned", Some(Holding::Owned)),
        ] {
            let fleet = scenario_fleet(&scenario, &data, holding).map_err(|e| e.to_string())?;
            let at = |lf| margin(&fleet_month(&fleet, lf, TYPICAL_YIELD_SHARE, rules));
            println!(
                "# {file} start fleet, {label}: {} at 70%, {} at 100%",
                pct(at(0.7)),
                pct(at(1.0))
            );
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1).peekable();
    if args.peek().map(String::as_str) == Some("economics") {
        let detail = args.nth(1);
        return match economics(detail.as_deref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        };
    }
    let result = parse_args(args).and_then(run);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
