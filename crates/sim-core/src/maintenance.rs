//! Heavy maintenance checks (turn pipeline stage 4).
//!
//! Every aircraft goes through a C check every `c_check_interval_turns` and
//! a D check every `d_check_interval_turns` (gameplay design doc, "Fleet
//! management"). A check takes the aircraft out of service for whole turns
//! and is paid when it starts. A D check includes a C check, so it restarts
//! both intervals. Line maintenance and A checks are not modelled as
//! downtime: they are part of each type's maintenance cost per block hour.
//!
//! An aircraft stores the turn its next C check and its next D check start.
//! It cannot fly from that turn on, so the planner and the UI already see
//! the gap while the player plans that month; stage 4 then moves it into
//! the hangar. The player may start a check early with
//! [`Command::StartCheck`](crate::command::Command::StartCheck), for example
//! to take aircraft out in the low season.
//!
//! # Determinism
//! Integer arithmetic only, apart from the cost, which is a share of the
//! list price rounded to whole cents.

use serde::{Deserialize, Serialize};

use crate::aircraft_type::AircraftType;
use crate::rules::MaintenanceRules;
use crate::world::{Aircraft, AircraftStatus, World};

/// Check turn of an aircraft whose checks are not scheduled yet: one loaded
/// from a save written before checks existed. [`schedule_unknown_checks`]
/// replaces it.
pub const UNSCHEDULED: u32 = u32::MAX;

/// Default for the check turns of a stored aircraft that has none.
pub(crate) fn unscheduled() -> u32 {
    UNSCHEDULED
}

/// A kind of heavy maintenance check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum CheckKind {
    /// The C check: about every two years, out of service for a turn.
    C,
    /// The D check (heavy maintenance visit): about every eight years,
    /// out of service for several turns. Includes a C check.
    D,
}

impl CheckKind {
    /// Turns between two checks of this kind.
    pub fn interval_turns(self, rules: &MaintenanceRules) -> u32 {
        match self {
            CheckKind::C => rules.c_check_interval_turns,
            CheckKind::D => rules.d_check_interval_turns,
        }
    }

    /// Turns the aircraft spends in the hangar.
    pub fn downtime_turns(self, rules: &MaintenanceRules) -> u32 {
        match self {
            CheckKind::C => rules.c_check_downtime_turns,
            CheckKind::D => rules.d_check_downtime_turns,
        }
    }
}

/// Cost of one check of an aircraft type: a share of its list price.
///
/// # Returns
/// Cents, rounded to the nearest cent.
pub fn check_cost_cents(aircraft_type: &AircraftType, kind: CheckKind, rules: &MaintenanceRules) -> i64 {
    let share = match kind {
        CheckKind::C => rules.c_check_cost_share,
        CheckKind::D => rules.d_check_cost_share,
    };
    (aircraft_type.list_price_cents as f64 * share).round() as i64
}

/// Turns the next C and D checks of an aircraft start, given how far it is
/// through each interval.
///
/// The aircraft is treated as if its last checks happened when its age was
/// a multiple of each interval, shifted by `phase` (a fraction in `0..1` of
/// each interval). Scenario fleets pass each aircraft's position within its
/// group as the phase, so aircraft delivered together do not all go into
/// the hangar in the same month.
///
/// # Arguments
/// * `age_months` - Age of the aircraft when it enters the fleet.
/// * `phase` - Numerator and denominator of the phase; `(0, 1)` for none.
/// * `from_turn` - Turn the aircraft enters the fleet.
///
/// # Returns
/// `(next_c_check_turn, next_d_check_turn)`, both after `from_turn`. A
/// brand-new aircraft with no phase gets its first checks a full interval
/// after delivery. The C check is moved past the D check when they would
/// coincide, since a D check includes it.
pub fn initial_check_turns(age_months: u32, phase: (u32, u32), from_turn: u32, rules: &MaintenanceRules) -> (u32, u32) {
    let (numerator, denominator) = (phase.0, phase.1.max(1));
    let next = |interval: u32| {
        let offset = numerator * interval / denominator;
        let since = (age_months + offset) % interval;
        from_turn + interval - since
    };
    let d = next(rules.d_check_interval_turns);
    let mut c = next(rules.c_check_interval_turns);
    if c >= d {
        // The D check comes first and restarts the C interval.
        c = d + rules.c_check_interval_turns;
    }
    (c, d)
}

/// The check an aircraft is due for at `turn`, if any: the D check when both
/// are due.
pub fn due_check(aircraft: &Aircraft, turn: u32) -> Option<CheckKind> {
    if aircraft.next_d_check_turn <= turn {
        Some(CheckKind::D)
    } else if aircraft.next_c_check_turn <= turn {
        Some(CheckKind::C)
    } else {
        None
    }
}

/// The next check of an aircraft and the turn it starts.
pub fn next_check(aircraft: &Aircraft) -> (CheckKind, u32) {
    if aircraft.next_d_check_turn <= aircraft.next_c_check_turn {
        (CheckKind::D, aircraft.next_d_check_turn)
    } else {
        (CheckKind::C, aircraft.next_c_check_turn)
    }
}

/// Moves an aircraft into the hangar for a check starting at `turn`:
/// sets its status and restarts the intervals the check covers.
///
/// # Returns
/// The turn it flies again.
pub fn start_check(aircraft: &mut Aircraft, kind: CheckKind, turn: u32, rules: &MaintenanceRules) -> u32 {
    let return_turn = turn + kind.downtime_turns(rules);
    aircraft.status = AircraftStatus::Maintenance {
        check: kind,
        return_turn,
    };
    // Intervals run from the start of the check, as in real maintenance
    // programmes counted in calendar months.
    aircraft.next_c_check_turn = turn + rules.c_check_interval_turns;
    if kind == CheckKind::D {
        aircraft.next_d_check_turn = turn + rules.d_check_interval_turns;
    }
    // A D check due before the C check's next turn would leave an aircraft
    // in the hangar twice in a row; the D check absorbs the C check.
    if aircraft.next_c_check_turn >= aircraft.next_d_check_turn {
        aircraft.next_c_check_turn = aircraft.next_d_check_turn + rules.c_check_interval_turns;
    }
    return_turn
}

/// Schedules the checks of every aircraft that has none ([`UNSCHEDULED`]),
/// from its age, as if it had joined the fleet now (or on delivery). Aircraft
/// are spread over the intervals by ID.
///
/// Called when a game is restored from a save written before checks existed.
pub fn schedule_unknown_checks(world: &mut World, rules: &MaintenanceRules) {
    let turn = world.date.turn_index();
    for aircraft in &mut world.aircraft {
        if aircraft.next_c_check_turn != UNSCHEDULED && aircraft.next_d_check_turn != UNSCHEDULED {
            continue;
        }
        let from = match aircraft.status {
            AircraftStatus::OnOrder { delivery_turn, .. } => delivery_turn.max(turn),
            _ => turn,
        };
        let (c, d) = initial_check_turns(aircraft.age_months, (aircraft.id.0 % 12, 12), from, rules);
        aircraft.next_c_check_turn = c;
        aircraft.next_d_check_turn = d;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> MaintenanceRules {
        MaintenanceRules {
            c_check_interval_turns: 24,
            c_check_downtime_turns: 1,
            c_check_cost_share: 0.004,
            d_check_interval_turns: 96,
            d_check_downtime_turns: 5,
            d_check_cost_share: 0.025,
            warning_turns: 3,
        }
    }

    #[test]
    fn a_new_aircraft_gets_its_first_checks_a_full_interval_after_delivery() {
        assert_eq!(initial_check_turns(0, (0, 1), 10, &rules()), (34, 106));
    }

    #[test]
    fn an_older_aircraft_is_part_way_through_its_intervals() {
        // 30 months old: 6 months since its last C check, 30 since its last D check.
        assert_eq!(initial_check_turns(30, (0, 1), 0, &rules()), (18, 66));
    }

    #[test]
    fn phases_spread_a_group_over_the_interval() {
        let starts: Vec<u32> = (0..4).map(|i| initial_check_turns(0, (i, 4), 0, &rules()).0).collect();
        assert_eq!(starts, vec![24, 18, 12, 6]);
    }

    #[test]
    fn a_c_check_falling_on_the_d_check_moves_after_it() {
        // 72 months old: C and D checks both due in 24 turns.
        let (c, d) = initial_check_turns(72, (0, 1), 0, &rules());
        assert_eq!(d, 24);
        assert_eq!(c, 48);
    }
}
