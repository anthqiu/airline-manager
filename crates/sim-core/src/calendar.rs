//! The in-game calendar.
//!
//! The game counts months from "Year 1, Month 1" and has no link to real
//! dates. One turn is one month. Months have their usual day counts and there
//! are no leap years, so a year always has 365 days.

use serde::{Deserialize, Serialize};

/// Days in each month of the in-game year, January first.
const DAYS_IN_MONTH: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/// A month of the in-game calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct GameDate {
    /// In-game year, starting at 1.
    pub year: u32,
    /// Month of the year, 1-12.
    pub month: u8,
}

impl GameDate {
    /// The first month of every new game.
    pub const START: GameDate = GameDate { year: 1, month: 1 };

    /// Returns the following month.
    pub fn next(self) -> GameDate {
        if self.month >= 12 {
            GameDate {
                year: self.year + 1,
                month: 1,
            }
        } else {
            GameDate {
                year: self.year,
                month: self.month + 1,
            }
        }
    }

    /// Number of days in this month (28-31).
    pub fn days(self) -> u32 {
        DAYS_IN_MONTH[usize::from(self.month.clamp(1, 12) - 1)]
    }

    /// Zero-based index of the month within the year, for 12-entry tables.
    pub fn month_index(self) -> usize {
        usize::from(self.month.clamp(1, 12) - 1)
    }

    /// Number of turns since [`GameDate::START`]; the start month is turn 0.
    pub fn turn_index(self) -> u32 {
        (self.year.saturating_sub(1)) * 12 + u32::from(self.month.clamp(1, 12)) - 1
    }

    /// Builds the date of a turn index (the inverse of [`GameDate::turn_index`]).
    pub fn from_turn_index(turn: u32) -> GameDate {
        GameDate {
            year: turn / 12 + 1,
            // The remainder is below 12, so it fits in a u8.
            month: (turn % 12) as u8 + 1,
        }
    }
}

impl std::fmt::Display for GameDate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Y{}-M{:02}", self.year, self.month)
    }
}

/// Scheduled departures of a weekly frequency in a month of `days` days.
///
/// A weekly template repeats `days / 7` times; the fraction is rounded to the
/// nearest whole departure (half rounds up).
pub fn departures_in_month(weekly: u32, days: u32) -> u32 {
    (weekly * days + 3) / 7
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_rolls_over_the_year() {
        assert_eq!(GameDate { year: 3, month: 12 }.next(), GameDate { year: 4, month: 1 });
        assert_eq!(GameDate { year: 3, month: 5 }.next(), GameDate { year: 3, month: 6 });
    }

    #[test]
    fn turn_index_round_trips() {
        for turn in 0..200 {
            assert_eq!(GameDate::from_turn_index(turn).turn_index(), turn);
        }
        assert_eq!(GameDate::START.turn_index(), 0);
    }

    #[test]
    fn year_has_365_days() {
        let total: u32 = (1..=12).map(|month| GameDate { year: 1, month }.days()).sum();
        assert_eq!(total, 365);
    }

    #[test]
    fn departures_scale_with_month_length() {
        assert_eq!(departures_in_month(7, 31), 31);
        assert_eq!(departures_in_month(7, 28), 28);
        assert_eq!(departures_in_month(14, 30), 60);
        assert_eq!(departures_in_month(1, 30), 4);
    }
}
