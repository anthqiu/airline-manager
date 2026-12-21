//! Plausibility checks for a headless run (milestone M1 exit criterion:
//! "60 turns without errors, metrics within reasonable ranges").
//!
//! The ranges are acceptance thresholds for balance runs, not gameplay
//! rules, so they live here rather than in `data/rules.toml`. They follow the
//! numeric baselines of the gameplay design doc ("Economic baselines"): break-
//! even load factor 70-75%, net margin target 5-8%, fuel about 25% of costs,
//! narrowbody utilisation 6 (beginner) to 12 (extreme) block hours a day. The
//! bands are wider than the targets because the reference scenario is not tuned for
//! a specific difficulty.

use std::ops::RangeInclusive;

use sim_core::report::{CommandOutcome, TurnReport};
use sim_core::scenario::PLAYER;

/// Run-average passenger load factor. Unit: basis points.
const LOAD_FACTOR_BP: RangeInclusive<i64> = 6500..=9200;
/// Run net margin (profit over revenue). Unit: basis points.
const NET_MARGIN_BP: RangeInclusive<i64> = -500..=1500;
/// Fuel as a share of all costs. Unit: basis points.
const FUEL_SHARE_BP: RangeInclusive<i64> = 1500..=3500;
/// Average block time per aircraft per day. Unit: minutes.
const UTILIZATION_MINUTES: RangeInclusive<i64> = 360..=720;
/// Share of scheduled flights that departed on time. Real airlines fly
/// about 70-85% on time. Unit: basis points.
const ON_TIME_BP: RangeInclusive<i64> = 7000..=9500;
/// Share of scheduled flights cancelled. Real airlines cancel 1-3%. Unit: basis points.
const CANCELLED_BP: RangeInclusive<i64> = 0..=300;

/// One failed check.
#[derive(Debug)]
pub struct Failure {
    /// What was measured.
    pub metric: &'static str,
    /// The measured value, formatted.
    pub value: String,
    /// The accepted range, formatted.
    pub expected: String,
}

fn ratio_bp(numerator: i128, denominator: i128) -> i64 {
    if denominator == 0 {
        0
    } else {
        (numerator * 10000 / denominator) as i64
    }
}

/// Checks the player airline's results over a whole run.
///
/// # Returns
/// The measured metrics as `(name, value in bp or minutes)` and the failures.
pub fn check_run(reports: &[TurnReport]) -> (Vec<(&'static str, i64)>, Vec<Failure>) {
    let mut seat_km = 0i128;
    let mut passenger_km = 0i128;
    let mut revenue = 0i128;
    let mut profit = 0i128;
    let mut fuel = 0i128;
    let mut costs = 0i128;
    let mut utilization = 0i128;
    let (mut scheduled, mut on_time, mut cancelled) = (0i128, 0i128, 0i128);
    let mut failures = Vec::new();
    for report in reports {
        let Some(a) = report.airlines.get(PLAYER.index()) else {
            continue;
        };
        seat_km += i128::from(a.seat_km);
        passenger_km += i128::from(a.passenger_km);
        revenue += i128::from(a.ledger.revenue());
        profit += i128::from(a.ledger.profit());
        fuel += i128::from(a.ledger.fuel_cents);
        costs += i128::from(a.ledger.costs());
        utilization += i128::from(a.utilization_minutes_per_day);
        scheduled += i128::from(a.flights_scheduled);
        on_time += i128::from(a.flights_on_time);
        cancelled += i128::from(a.flights_cancelled);
        for (index, outcome) in report.commands.iter().enumerate() {
            if let CommandOutcome::Rejected { error } = outcome {
                failures.push(Failure {
                    metric: "scripted command",
                    value: format!("{} command {}: {error}", report.date, index + 1),
                    expected: "applied".into(),
                });
            }
        }
        if report
            .events
            .iter()
            .any(|e| matches!(e, sim_core::report::TurnEvent::Bankrupt { .. }))
        {
            failures.push(Failure {
                metric: "bankruptcy",
                value: report.date.to_string(),
                expected: "none".into(),
            });
        }
    }
    let turns = reports.len().max(1) as i128;
    let metrics = vec![
        ("load_factor_bp", ratio_bp(passenger_km, seat_km)),
        ("net_margin_bp", ratio_bp(profit, revenue)),
        ("fuel_share_bp", ratio_bp(fuel, costs)),
        ("utilization_minutes_per_day", (utilization / turns) as i64),
        ("on_time_bp", ratio_bp(on_time, scheduled)),
        ("cancelled_bp", ratio_bp(cancelled, scheduled)),
    ];
    let ranges = [
        &LOAD_FACTOR_BP,
        &NET_MARGIN_BP,
        &FUEL_SHARE_BP,
        &UTILIZATION_MINUTES,
        &ON_TIME_BP,
        &CANCELLED_BP,
    ];
    for ((metric, value), range) in metrics.iter().zip(ranges) {
        if !range.contains(value) {
            failures.push(Failure {
                metric,
                value: value.to_string(),
                expected: format!("{}..={}", range.start(), range.end()),
            });
        }
    }
    (metrics, failures)
}
