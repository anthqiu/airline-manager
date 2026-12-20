//! Quick estimates: what a pending change would do to next month's results.
//!
//! The program design doc ("Interaction") asks for a fast preview when the
//! player moves a fare slider or changes a frequency. An estimate runs the
//! next month twice on copies of the world, once with the commands already
//! queued and once with the proposed change added, using expected values
//! instead of random draws (no demand noise, expected no-shows). The world
//! itself is never changed.

use serde::Serialize;

use crate::command::{Command, CommandError, validate};
use crate::game_data::GameData;
use crate::ids::{AirlineId, RouteId};
use crate::report::{RouteReport, TurnReport};
use crate::turn::{SimMode, run_month};
use crate::world::World;

/// Expected results of one route for one month.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RouteOutlook {
    /// Passengers flown, both directions.
    pub passengers: u32,
    /// Seats flown, both directions.
    pub seats: u32,
    /// Passenger load factor over both directions. Unit: basis points.
    pub load_factor_bp: u32,
    /// Revenue. Unit: cents.
    pub revenue_cents: i64,
    /// Profit after the route's share of fixed costs. Unit: cents.
    pub profit_cents: i64,
}

impl RouteOutlook {
    /// Summarises a route's report.
    pub fn from_report(report: &RouteReport) -> RouteOutlook {
        let passengers: u32 = report.directions.iter().map(|d| d.settlement.boarded).sum();
        let seats: u32 = report.directions.iter().map(|d| d.departures * d.seats).sum();
        RouteOutlook {
            passengers,
            seats,
            load_factor_bp: (u64::from(passengers) * 10000)
                .checked_div(u64::from(seats))
                .unwrap_or(0) as u32,
            revenue_cents: report.ledger.revenue(),
            profit_cents: report.ledger.profit(),
        }
    }
}

/// Expected results of the airline for one month.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AirlineOutlook {
    /// Passengers flown.
    pub passengers: u32,
    /// Passenger load factor. Unit: basis points.
    pub load_factor_bp: u32,
    /// Revenue. Unit: cents.
    pub revenue_cents: i64,
    /// Profit. Unit: cents.
    pub profit_cents: i64,
}

/// Before-and-after outlook of a proposed change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ChangeEstimate {
    /// The route the estimate focuses on, if any.
    pub route: Option<RouteId>,
    /// That route without the change (`None` if it does not fly yet).
    pub route_before: Option<RouteOutlook>,
    /// That route with the change (`None` if the change closes it).
    pub route_after: Option<RouteOutlook>,
    /// The whole airline without the change.
    pub airline_before: AirlineOutlook,
    /// The whole airline with the change.
    pub airline_after: AirlineOutlook,
}

/// Simulates the next month on a copy of the world with expected values.
///
/// # Arguments
/// * `world` - The world before the month; not changed.
/// * `data` - Static game data.
/// * `commands` - Commands to apply first, in order. Rejected ones are
///   listed in the report like in a real turn.
///
/// # Determinism
/// Draws no demand noise and no no-shows; the economy step still uses its
/// seeded stream, so the result is the same on every call.
pub fn expected_month(world: &World, data: &GameData, commands: &[Command]) -> TurnReport {
    let mut copy = world.clone();
    run_month(&mut copy, data, commands, SimMode::Expected, &mut |_| {})
}

/// Estimates what adding `change` to the queued commands does to next month.
///
/// # Arguments
/// * `world` - The committed world (queued commands not yet applied).
/// * `data` - Static game data.
/// * `airline` - The airline whose results are compared.
/// * `queued` - Commands already queued for this turn.
/// * `change` - The proposed command.
/// * `route` - The route to report on; for a new route pass `None` and the
///   route the change opens is used.
///
/// # Errors
/// The [`CommandError`] of `change` if it would be rejected after the queued commands.
pub fn estimate_change(
    world: &World,
    data: &GameData,
    airline: AirlineId,
    queued: &[Command],
    change: &Command,
    route: Option<RouteId>,
) -> Result<ChangeEstimate, CommandError> {
    let mut preview = world.clone();
    for command in queued {
        // Queued commands were validated when queued; one that no longer
        // applies is simply skipped, as the real turn would reject it.
        let _ = crate::command::apply(&mut preview, data, command);
    }
    validate(&preview, data, change)?;
    // A new route gets the next free ID.
    let opened = match change {
        Command::OpenRoute { .. } => Some(RouteId(preview.routes.len() as u32)),
        _ => None,
    };
    let route = route.or(opened);
    let before = expected_month(world, data, queued);
    let mut with_change = queued.to_vec();
    with_change.push(change.clone());
    let after = expected_month(world, data, &with_change);
    let route_outlook = |report: &TurnReport| {
        route.and_then(|id| {
            report
                .routes
                .iter()
                .find(|r| r.route == id)
                .map(RouteOutlook::from_report)
        })
    };
    Ok(ChangeEstimate {
        route,
        route_before: route_outlook(&before),
        route_after: route_outlook(&after),
        airline_before: airline_outlook(&before, airline),
        airline_after: airline_outlook(&after, airline),
    })
}

fn airline_outlook(report: &TurnReport, airline: AirlineId) -> AirlineOutlook {
    report
        .airlines
        .iter()
        .find(|a| a.airline == airline)
        .map(|a| AirlineOutlook {
            passengers: a.passengers,
            load_factor_bp: a.load_factor_bp,
            revenue_cents: a.ledger.revenue(),
            profit_cents: a.ledger.profit(),
        })
        .unwrap_or_default()
}
