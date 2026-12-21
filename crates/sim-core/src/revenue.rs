//! Revenue management: how many seats each route sells at discount fares.
//!
//! The gameplay design doc simplifies revenue management to a fare ladder and
//! the share of seats protected for the dearer buckets. M4 frames that knob
//! as the *discount seat share*: the seats the discount buckets (economy
//! saver and discount, the discount bucket of business and premium economy)
//! may sell. Airlines sell fewer discount seats in peak months and more in
//! low months; a route picks its share in one of three ways
//! ([`DiscountMode`]):
//!
//! * `manual` - a fixed share (the route's `protection_bp` is its complement);
//! * `auto` - each month from the route's demand factor;
//! * `seasonal` - one share each for low, mid and peak months.
//!
//! The *demand factor* of a route is this month's expected demand of its
//! markets over an average month at a neutral economy (see
//! [`route_demand_factor`]): above 1 in peak months and booms, below 1 in
//! low months and recessions.

use serde::{Deserialize, Serialize};

use crate::cabin::CabinClass;
use crate::calendar::GameDate;
use crate::demand::{SegmentDemand, month_conditions, monthly_demand};
use crate::game_data::GameData;
use crate::ids::{AirportId, MarketId};
use crate::report::MarketReport;
use crate::rules::BookingRules;
use crate::world::World;

/// How a route chooses its discount seat share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DiscountMode {
    /// A fixed share: 10000 minus the route's `protection_bp`. The default
    /// for routes saved before discount modes existed.
    #[default]
    Manual,
    /// Follows the route's demand factor each month (`[booking]` auto keys).
    Auto,
    /// One share for each kind of month. Unit: basis points, each 0..=10000.
    Seasonal {
        /// Share in low months.
        low_bp: u16,
        /// Share in ordinary months.
        mid_bp: u16,
        /// Share in peak months.
        peak_bp: u16,
    },
}

/// Kind of month for a route, from its demand factor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum DemandSeason {
    /// Demand factor below `low_season_below`.
    Low,
    /// Between the two thresholds.
    Mid,
    /// Demand factor above `peak_season_above`.
    Peak,
}

impl DemandSeason {
    /// Classifies a demand factor.
    pub fn of(factor: f64, rules: &BookingRules) -> DemandSeason {
        if factor < rules.low_season_below {
            DemandSeason::Low
        } else if factor > rules.peak_season_above {
            DemandSeason::Peak
        } else {
            DemandSeason::Mid
        }
    }
}

/// The discount seat share a route sells this month.
///
/// # Arguments
/// * `mode` - The route's discount mode.
/// * `protection_bp` - The route's protected share (manual mode).
/// * `factor` - The route's demand factor this month.
/// * `rules` - Auto-mode parameters and season thresholds.
///
/// # Returns
/// A fraction within 0..=1.
pub fn discount_share(mode: DiscountMode, protection_bp: u16, factor: f64, rules: &BookingRules) -> f64 {
    let bp = |v: u16| f64::from(v.min(10000)) / 10000.0;
    match mode {
        DiscountMode::Manual => 1.0 - bp(protection_bp),
        DiscountMode::Auto => {
            let [low, high] = rules.auto_discount_range;
            (rules.auto_discount_base + rules.auto_discount_sensitivity * (1.0 - factor)).clamp(low, high)
        }
        DiscountMode::Seasonal {
            low_bp,
            mid_bp,
            peak_bp,
        } => match DemandSeason::of(factor, rules) {
            DemandSeason::Low => bp(low_bp),
            DemandSeason::Mid => bp(mid_bp),
            DemandSeason::Peak => bp(peak_bp),
        },
    }
}

/// A fare bucket, for the ticket sales tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum FareBucket {
    /// Economy bucket 0, the cheapest.
    Saver,
    /// Economy bucket 1.
    Discount,
    /// Economy bucket 2, the base fare.
    Standard,
    /// Economy bucket 3, refundable.
    Flex,
    /// The discount bucket of business or premium economy.
    CabinDiscount,
    /// The full fare of business or premium economy, or the one fare of first.
    CabinFull,
}

/// Tickets sold in one bucket of one cabin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TicketSales {
    /// The cabin.
    pub class: CabinClass,
    /// The bucket.
    pub bucket: FareBucket,
    /// Tickets sold (economy, no-shows included) or passengers flown
    /// (premium cabins).
    pub sold: u32,
    /// Ticket revenue after refunds. Unit: cents.
    pub revenue_cents: i64,
}

/// Adds up the tickets sold per cabin and bucket over some market reports.
///
/// # Returns
/// Ten rows in a fixed order: first; business discount and full; premium
/// economy discount and full; economy saver, discount, standard and flex.
pub fn ticket_sales<'a>(markets: impl IntoIterator<Item = &'a MarketReport>) -> Vec<TicketSales> {
    const ECONOMY: [FareBucket; 4] = [
        FareBucket::Saver,
        FareBucket::Discount,
        FareBucket::Standard,
        FareBucket::Flex,
    ];
    let mut rows: Vec<TicketSales> = Vec::with_capacity(10);
    let row = |class, bucket| TicketSales {
        class,
        bucket,
        sold: 0,
        revenue_cents: 0,
    };
    rows.push(row(CabinClass::First, FareBucket::CabinFull));
    for class in [CabinClass::Business, CabinClass::PremiumEconomy] {
        rows.push(row(class, FareBucket::CabinDiscount));
        rows.push(row(class, FareBucket::CabinFull));
    }
    for bucket in ECONOMY {
        rows.push(row(CabinClass::Economy, bucket));
    }
    for m in markets {
        rows[0].sold += m.premium_sold[0][1];
        rows[0].revenue_cents += m.premium_bucket_revenue_cents[0][1];
        for c in 1..3 {
            for b in 0..2 {
                let r = &mut rows[1 + (c - 1) * 2 + b];
                r.sold += m.premium_sold[c][b];
                r.revenue_cents += m.premium_bucket_revenue_cents[c][b];
            }
        }
        for b in 0..4 {
            rows[5 + b].sold += m.economy.sold[b];
            rows[5 + b].revenue_cents += m.economy.bucket_revenue_cents[b];
        }
    }
    rows
}

/// Every market between a list of stops, both directions, in stop order.
pub fn stop_markets(data: &GameData, stops: &[AirportId]) -> Vec<MarketId> {
    let cities: Vec<_> = stops
        .iter()
        .map(|s| data.airport_city.get(s.index()).copied().flatten())
        .collect();
    let mut markets = Vec::new();
    for i in 0..cities.len() {
        for j in i + 1..cities.len() {
            let (Some(a), Some(b)) = (cities[i], cities[j]) else {
                continue;
            };
            if a == b {
                continue;
            }
            markets.extend(data.market_id(a, b));
            markets.extend(data.market_id(b, a));
        }
    }
    markets
}

/// Demand factor of a list of stops in the world's current month: expected
/// demand of its markets with the current economy, over the mean of the 12
/// months of the same year at a neutral economy.
///
/// # Returns
/// 1.0 if no pair of stops is a market.
///
/// # Determinism
/// Uses `libm` through [`monthly_demand`]; no RNG.
pub fn route_demand_factor(world: &World, data: &GameData, stops: &[AirportId]) -> f64 {
    let markets = stop_markets(data, stops);
    if markets.is_empty() {
        return 1.0;
    }
    let reference = SegmentDemand {
        business: 1.0,
        leisure: 1.0,
    };
    let growth = world.settings.demand_growth_per_year;
    let total = |conditions: &crate::demand::DemandConditions<'_>| -> f64 {
        markets
            .iter()
            .map(|&id| {
                let m = data.market(id);
                monthly_demand(
                    m,
                    data.city(m.origin),
                    data.city(m.destination),
                    reference,
                    conditions,
                    &data.rules,
                )
                .total()
            })
            .sum()
    };
    let now = total(&crate::demand::current_conditions(world, data));
    let average: f64 = (1..=12u8)
        .map(|month| {
            let date = GameDate {
                year: world.date.year,
                month,
            };
            total(&month_conditions(data, date, growth, 1.0, |_| 1.0))
        })
        .sum::<f64>()
        / 12.0;
    if average > 0.0 { now / average } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Rules;

    fn rules() -> BookingRules {
        Rules::from_toml(include_str!("../../../data/rules.toml"))
            .unwrap()
            .booking
    }

    #[test]
    fn auto_sells_fewer_discount_seats_in_peaks() {
        let r = rules();
        let peak = discount_share(DiscountMode::Auto, 0, 1.15, &r);
        let normal = discount_share(DiscountMode::Auto, 0, 1.0, &r);
        let low = discount_share(DiscountMode::Auto, 0, 0.85, &r);
        assert!(peak < normal && normal < low);
        assert!((normal - r.auto_discount_base).abs() < 1e-12);
        let extreme = discount_share(DiscountMode::Auto, 0, 3.0, &r);
        assert_eq!(extreme, r.auto_discount_range[0]);
    }

    #[test]
    fn manual_and_seasonal_shares() {
        let r = rules();
        assert!((discount_share(DiscountMode::Manual, 2500, 1.3, &r) - 0.75).abs() < 1e-12);
        let mode = DiscountMode::Seasonal {
            low_bp: 9000,
            mid_bp: 7000,
            peak_bp: 4000,
        };
        assert!((discount_share(mode, 0, 0.8, &r) - 0.9).abs() < 1e-12);
        assert!((discount_share(mode, 0, 1.0, &r) - 0.7).abs() < 1e-12);
        assert!((discount_share(mode, 0, 1.2, &r) - 0.4).abs() < 1e-12);
    }
}
