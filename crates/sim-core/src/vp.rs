//! Vice presidents: AI managers the player hires to run parts of the
//! airline (gameplay design doc, "Service level and automation": per-system
//! automation; M3 decision: skill levels, salary and revenue share).
//!
//! Each [`VpRole`] covers one system. A hired VP decides that system's
//! commands in stage 2 of the turn, with the same planner the AI airlines
//! use (`sim-ai`), on the world at the start of the turn and last month's
//! report. A VP never overrides the player: its commands on a route the
//! player changed this turn, or its loans when the player borrowed or repaid,
//! are dropped. Higher skill reviews more routes, reacts to smaller swings
//! and looks wider for new routes; it costs more.
//!
//! VPs are paid in stage 9 ([`Ledger::management_cents`](crate::finance::Ledger::management_cents)):
//! a salary per aircraft in the fleet, or on the revenue-share plan a
//! smaller salary plus a share of the month's revenue.

use serde::{Deserialize, Serialize};

use crate::command::Command;
use crate::ids::AirlineId;
use crate::report::TurnReport;
use crate::world::{Airline, World};

/// The highest skill level. Skill levels run from 1 to this.
pub const MAX_SKILL: u8 = 5;

/// The system a VP runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum VpRole {
    /// Fare levels of every route, moved with its load factor.
    Pricing,
    /// Weekly round trips, closing routes that keep losing money and
    /// opening new routes with idle aircraft.
    Network,
    /// Leasing aircraft when the network is full.
    Fleet,
    /// Borrowing to keep a cash reserve and repaying debt above it.
    Finance,
    /// Lounges, hotels and concessions at the airports the airline flies
    /// from, and stadium naming rights in its hub cities (see [`crate::property`]).
    AirportBusiness,
}

impl VpRole {
    /// Every role, in display order.
    pub const ALL: [VpRole; 5] = [
        VpRole::Pricing,
        VpRole::Network,
        VpRole::Fleet,
        VpRole::Finance,
        VpRole::AirportBusiness,
    ];
}

/// How a VP is paid.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum VpPlan {
    /// The full salary for the skill level.
    #[default]
    Salary,
    /// Part of the salary plus a share of the month's revenue.
    RevenueShare,
}

/// A VP the airline has hired.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct Vp {
    /// The system the VP runs.
    pub role: VpRole,
    /// Skill level, 1..=[`MAX_SKILL`].
    pub skill: u8,
    /// How the VP is paid.
    pub plan: VpPlan,
    /// Turn index at which the VP was hired.
    pub hired_turn: u32,
}

/// VP pay (`[vp]` in `rules.toml`).
#[allow(missing_docs)] // Fields mirror `rules.toml`, where each key is documented.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VpRules {
    pub salary_cents_per_aircraft: [i64; MAX_SKILL as usize],
    pub revenue_share_salary_share: f64,
    pub revenue_share_bp: [u32; MAX_SKILL as usize],
    pub intel_role: VpRole,
}

impl VpRules {
    /// Monthly pay of one VP. Unit: cents.
    ///
    /// # Arguments
    /// * `vp` - The VP.
    /// * `aircraft` - Aircraft in the airline's fleet this month.
    /// * `revenue_cents` - The airline's revenue this month.
    ///
    /// # Determinism
    /// Rounds the salary share and the revenue share to whole cents.
    pub fn monthly_pay_cents(&self, vp: &Vp, aircraft: u32, revenue_cents: i64) -> i64 {
        let level = usize::from(vp.skill.clamp(1, MAX_SKILL) - 1);
        let salary = self.salary_cents_per_aircraft[level] * i64::from(aircraft);
        match vp.plan {
            VpPlan::Salary => salary,
            VpPlan::RevenueShare => {
                let fixed = (salary as f64 * self.revenue_share_salary_share).round() as i64;
                fixed + revenue_cents.max(0) * i64::from(self.revenue_share_bp[level]) / 10_000
            }
        }
    }
}

impl Airline {
    /// The VP running a role, if one is hired.
    pub fn vp(&self, role: VpRole) -> Option<&Vp> {
        self.vps.iter().find(|v| v.role == role)
    }
}

/// One command a VP gave, for the report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct VpAction {
    /// The airline.
    pub airline: AirlineId,
    /// The VP's role.
    pub role: VpRole,
    /// The command, as applied.
    pub command: Command,
}

/// Whether a VP's command touches something the player changed this turn,
/// so the player's decision wins and the VP's is dropped.
///
/// # Arguments
/// * `vp_command` - The VP's command.
/// * `player_commands` - The player's commands this turn.
pub fn conflicts_with_player(vp_command: &Command, player_commands: &[Command]) -> bool {
    use Command as C;
    let route_of = |c: &Command| match c {
        C::CloseRoute { route }
        | C::SetRouteFleet { route, .. }
        | C::SetFareLevels { route, .. }
        | C::SetProtection { route, .. }
        | C::SetDiscountMode { route, .. }
        | C::SetFareFactor { route, .. }
        | C::SetOverbooking { route, .. }
        | C::SetRouteService { route, .. } => Some(*route),
        _ => None,
    };
    let is_finance = |c: &Command| matches!(c, C::Borrow { .. } | C::Repay { .. });
    let property_of = |c: &Command| match c {
        C::BuildProperty { airport, property, .. } | C::SellProperty { airport, property, .. } => {
            Some((*airport, *property))
        }
        _ => None,
    };
    let stadium_of = |c: &Command| match c {
        C::BuyNamingRights { city, .. } | C::EndNamingRights { city, .. } => Some(*city),
        _ => None,
    };
    if let Some(p) = property_of(vp_command) {
        return player_commands.iter().any(|c| property_of(c) == Some(p));
    }
    if let Some(city) = stadium_of(vp_command) {
        return player_commands.iter().any(|c| stadium_of(c) == Some(city));
    }
    if let Some(route) = route_of(vp_command) {
        return player_commands.iter().any(|c| route_of(c) == Some(route));
    }
    if is_finance(vp_command) {
        return player_commands.iter().any(is_finance);
    }
    false
}

/// One role on the VP screen.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct VpRow {
    /// The role.
    pub role: VpRole,
    /// The VP running it, if any.
    pub vp: Option<Vp>,
    /// Monthly cost of a VP at each skill level (index 0 = skill 1) on the
    /// salary plan, at the current fleet. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "Array<number>"))]
    pub salary_cents: Vec<i64>,
    /// The same on the revenue-share plan, at last month's revenue. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "Array<number>"))]
    pub revenue_share_cents: Vec<i64>,
    /// Commands the VP gave last month.
    pub actions_last_month: Vec<Command>,
}

/// The VP screen: one row per role.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct VpOverview {
    /// Rows in [`VpRole::ALL`] order.
    pub roles: Vec<VpRow>,
    /// The highest skill level.
    pub max_skill: u8,
    /// Revenue share by skill on the revenue-share plan. Unit: basis points of revenue.
    pub revenue_share_bp: Vec<u32>,
    /// Share of the salary paid on the revenue-share plan, in basis points.
    pub revenue_share_salary_bp: u32,
    /// What all hired VPs cost last month. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub cost_last_month_cents: i64,
    /// The role whose VP unlocks market intelligence (competitors' routes,
    /// fleets, fares and results).
    pub intel_role: VpRole,
}

/// Builds the VP screen for one airline.
///
/// # Arguments
/// * `world` - The world as the player sees it.
/// * `rules` - VP pay rules.
/// * `viewer` - The airline.
/// * `last` - Last month's report, for revenue and the VPs' actions.
///
/// # Returns
/// `None` when the airline does not exist.
pub fn vp_overview(world: &World, rules: &VpRules, viewer: AirlineId, last: Option<&TurnReport>) -> Option<VpOverview> {
    let airline = world.airline(viewer)?;
    let aircraft = world
        .aircraft
        .iter()
        .filter(|a| a.airline == viewer && a.is_in_fleet())
        .count() as u32;
    let last_airline = last.and_then(|r| r.airlines.get(viewer.index()));
    let revenue = last_airline.map_or(0, |r| r.ledger.revenue());
    let roles = VpRole::ALL
        .into_iter()
        .map(|role| {
            let cost = |plan: VpPlan| {
                (1..=MAX_SKILL)
                    .map(|skill| {
                        let vp = Vp {
                            role,
                            skill,
                            plan,
                            hired_turn: 0,
                        };
                        rules.monthly_pay_cents(&vp, aircraft, revenue)
                    })
                    .collect()
            };
            VpRow {
                role,
                vp: airline.vp(role).copied(),
                salary_cents: cost(VpPlan::Salary),
                revenue_share_cents: cost(VpPlan::RevenueShare),
                actions_last_month: last
                    .map(|r| {
                        r.vp_actions
                            .iter()
                            .filter(|a| a.airline == viewer && a.role == role)
                            .map(|a| a.command.clone())
                            .collect()
                    })
                    .unwrap_or_default(),
            }
        })
        .collect();
    Some(VpOverview {
        roles,
        max_skill: MAX_SKILL,
        revenue_share_bp: rules.revenue_share_bp.to_vec(),
        revenue_share_salary_bp: (rules.revenue_share_salary_share * 10_000.0).round() as u32,
        cost_last_month_cents: last_airline.map_or(0, |r| r.ledger.management_cents),
        intel_role: rules.intel_role,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> VpRules {
        VpRules {
            salary_cents_per_aircraft: [100, 200, 300, 400, 500],
            revenue_share_salary_share: 0.5,
            intel_role: VpRole::Network,
            revenue_share_bp: [10, 20, 30, 40, 50],
        }
    }

    #[test]
    fn pay_follows_skill_and_plan() {
        let mut vp = Vp {
            role: VpRole::Pricing,
            skill: 3,
            plan: VpPlan::Salary,
            hired_turn: 0,
        };
        assert_eq!(rules().monthly_pay_cents(&vp, 10, 1_000_000), 3000);
        vp.plan = VpPlan::RevenueShare;
        // Half the salary plus 0.3% of revenue.
        assert_eq!(rules().monthly_pay_cents(&vp, 10, 1_000_000), 1500 + 3000);
        // No share of a negative revenue.
        assert_eq!(rules().monthly_pay_cents(&vp, 10, -5), 1500);
    }

    #[test]
    fn the_player_wins_conflicts() {
        use crate::ids::{AirlineId, RouteId};
        let route = RouteId(4);
        let vp_fare = Command::SetFareLevels {
            route,
            fare_levels_bp: [10000; 4],
        };
        let player_close = Command::CloseRoute { route };
        let other = Command::CloseRoute { route: RouteId(5) };
        assert!(conflicts_with_player(&vp_fare, &[player_close]));
        assert!(!conflicts_with_player(&vp_fare, std::slice::from_ref(&other)));
        let vp_loan = Command::Borrow {
            airline: AirlineId(0),
            amount_cents: 1,
        };
        let player_repay = Command::Repay {
            airline: AirlineId(0),
            amount_cents: 1,
        };
        assert!(conflicts_with_player(&vp_loan, &[player_repay]));
        assert!(!conflicts_with_player(&vp_loan, &[other]));
    }
}
