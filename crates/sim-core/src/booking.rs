//! Booking simulation (turn pipeline stage 7, second half).
//!
//! Revenue management is simplified to three knobs per route (gameplay design
//! doc, "Fares and revenue management"): a base fare, a fare ladder of four
//! economy buckets, and the share of seats protected for the top buckets, plus
//! an overbooking rate.
//!
//! For speed, all departures of a route direction in a month share one
//! *representative flight* (program design doc, "Core algorithms"): demand per
//! departure is booked once with expected values, then multiplied by the
//! number of departures. Randomness only enters when no-shows are drawn for
//! the whole month.
//!
//! Booking runs in four periods, earliest first. In each period leisure
//! passengers book first, then business passengers. Each passenger buys the
//! cheapest bucket that is on sale, has room and is acceptable to the segment:
//! leisure passengers accept buckets `leisure_min_bucket..=leisure_max_bucket`
//! and only `leisure_upsell_rate` of them buy a dearer one; business
//! passengers buy from `business_min_bucket` upwards. Buckets below
//! `business_min_bucket` stop selling once the unprotected seats are gone.

use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::demand::SegmentDemand;
use crate::rng::standard_normal;
use crate::rules::BookingRules;

/// Inputs of one representative flight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlightInput {
    /// Installed seats.
    pub seats: f64,
    /// Overbooking rate as a fraction (0.03 = sell 3% more than seats).
    pub overbooking: f64,
    /// Share of seats protected for buckets from `business_min_bucket` up.
    pub protection: f64,
    /// Business passengers who want this departure.
    pub business_demand: f64,
    /// Leisure passengers who want this departure.
    pub leisure_demand: f64,
}

/// Bookings of one representative flight (expected, fractional).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FlightBookings {
    /// Tickets sold per bucket, cheapest first.
    pub sold: [f64; 4],
    /// Tickets sold to business passengers.
    pub business: f64,
    /// Tickets sold to leisure passengers.
    pub leisure: f64,
}

impl FlightBookings {
    /// All tickets sold.
    pub fn total(&self) -> f64 {
        self.sold.iter().sum()
    }
}

/// Room left in `bucket` given what has been sold so far.
fn room(bucket: usize, sold: &[f64; 4], input: &FlightInput, rules: &BookingRules) -> f64 {
    let total: f64 = sold.iter().sum();
    let authorized = input.seats * (1.0 + input.overbooking);
    let mut room = authorized - total;
    if bucket < rules.business_min_bucket {
        let unprotected = authorized - input.seats * input.protection;
        room = room.min(unprotected - total);
    }
    if bucket == 0 {
        room = room.min(input.seats * rules.saver_max_share - sold[0]);
    }
    room.max(0.0)
}

/// Books one representative flight.
///
/// # Returns
/// Expected tickets per bucket. The total never exceeds
/// `seats * (1 + overbooking)`.
///
/// # Determinism
/// No RNG; plain arithmetic in a fixed order.
pub fn book_flight(input: &FlightInput, rules: &BookingRules) -> FlightBookings {
    let mut bookings = FlightBookings::default();
    for period in 0..4 {
        let on_sale = |bucket: usize| rules.open_until_period[bucket] > period;

        // Leisure passengers: the cheapest acceptable bucket with room, then a
        // fraction of the rest buys the cheapest dearer bucket.
        let mut leisure = input.leisure_demand * rules.leisure_period_weights[period];
        for bucket in rules.leisure_min_bucket..=rules.leisure_max_bucket {
            if leisure <= 0.0 {
                break;
            }
            if on_sale(bucket) {
                let take = leisure.min(room(bucket, &bookings.sold, input, rules));
                bookings.sold[bucket] += take;
                bookings.leisure += take;
                leisure -= take;
            }
        }
        if leisure > 0.0
            && let Some(bucket) =
                (rules.leisure_max_bucket + 1..4).find(|&b| on_sale(b) && room(b, &bookings.sold, input, rules) > 0.0)
        {
            let take = (leisure * rules.leisure_upsell_rate).min(room(bucket, &bookings.sold, input, rules));
            bookings.sold[bucket] += take;
            bookings.leisure += take;
        }

        let mut business = input.business_demand * rules.business_period_weights[period];
        for bucket in rules.business_min_bucket..4 {
            if business <= 0.0 {
                break;
            }
            if on_sale(bucket) {
                let take = business.min(room(bucket, &bookings.sold, input, rules));
                bookings.sold[bucket] += take;
                bookings.business += take;
                business -= take;
            }
        }
    }
    bookings
}

/// A month of bookings, no-shows and boardings for one route direction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct MonthSettlement {
    /// Tickets sold per bucket.
    pub sold: [u32; 4],
    /// Ticket holders per bucket who did not show up.
    pub no_shows: [u32; 4],
    /// Tickets sold to business passengers (the rest went to leisure).
    pub business_sold: u32,
    /// Passengers flown.
    pub boarded: u32,
    /// Passengers who showed up but found no seat.
    pub denied: u32,
    /// Ticket revenue after refunds to refundable no-shows. Unit: cents.
    pub ticket_revenue_cents: i64,
    /// `ticket_revenue_cents` split by bucket. Absent (zero) in reports
    /// written before M4. Unit: cents.
    #[serde(default)]
    pub bucket_revenue_cents: [i64; 4],
}

impl MonthSettlement {
    /// Adds another settlement of the same market.
    pub fn add(&mut self, other: &Self) {
        for b in 0..4 {
            self.sold[b] += other.sold[b];
            self.no_shows[b] += other.no_shows[b];
            self.bucket_revenue_cents[b] += other.bucket_revenue_cents[b];
        }
        self.business_sold += other.business_sold;
        self.boarded += other.boarded;
        self.denied += other.denied;
        self.ticket_revenue_cents += other.ticket_revenue_cents;
    }

    /// All tickets sold.
    pub fn sold_total(&self) -> u32 {
        self.sold.iter().sum()
    }
}

/// Standard normal cumulative distribution function.
fn normal_cdf(z: f64) -> f64 {
    0.5 * libm::erfc(-z / core::f64::consts::SQRT_2)
}

/// Standard normal density.
fn normal_pdf(z: f64) -> f64 {
    libm::exp(-0.5 * z * z) / libm::sqrt(2.0 * core::f64::consts::PI)
}

/// Expected passengers above capacity on one departure, `E[max(0, X - seats)]`
/// for `X ~ Normal(mean, sd^2)`.
fn expected_excess(mean: f64, sd: f64, seats: f64) -> f64 {
    if sd <= 0.0 {
        return (mean - seats).max(0.0);
    }
    let z = (seats - mean) / sd;
    (sd * normal_pdf(z) + (mean - seats) * (1.0 - normal_cdf(z))).max(0.0)
}

/// Settles a month: scales the representative flight, draws no-shows and
/// computes denied boardings and ticket revenue.
///
/// # Arguments
/// * `flight` - Bookings of the representative flight.
/// * `departures` - Departures this month in this direction.
/// * `seats` - Installed seats per departure.
/// * `fares_cents` - Price of each bucket in cents.
/// * `rules` - No-show rates and refund rules.
/// * `rng` - The booking stage's random stream.
///
/// # Returns
/// Whole-passenger counts. `boarded <= seats * departures` and
/// `sold_total <= seats * (1 + overbooking) * departures` always hold.
///
/// # Determinism
/// Draws exactly four normal deviates (one per bucket) from `rng`, in bucket
/// order, even for buckets with no sales. Uses `libm` for `sqrt`, `exp`, `erfc`.
pub fn settle_month(
    flight: &FlightBookings,
    departures: u32,
    seats: u32,
    fares_cents: &[i64; 4],
    rules: &BookingRules,
    rng: &mut ChaCha8Rng,
) -> MonthSettlement {
    settle_with(flight, departures, seats, fares_cents, rules, || standard_normal(rng))
}

/// Settles a month like [`settle_month`] but with the expected number of
/// no-shows instead of a random draw. Used by quick estimates.
///
/// # Determinism
/// Draws no random numbers.
pub fn settle_month_expected(
    flight: &FlightBookings,
    departures: u32,
    seats: u32,
    fares_cents: &[i64; 4],
    rules: &BookingRules,
) -> MonthSettlement {
    settle_with(flight, departures, seats, fares_cents, rules, || 0.0)
}

/// Shared body of the two settlement functions; `deviate` supplies one
/// standard normal value per bucket, in bucket order.
fn settle_with(
    flight: &FlightBookings,
    departures: u32,
    seats: u32,
    fares_cents: &[i64; 4],
    rules: &BookingRules,
    mut deviate: impl FnMut() -> f64,
) -> MonthSettlement {
    let n = f64::from(departures);
    let mut out = MonthSettlement::default();
    // Flooring each bucket keeps the month total at or below the authorized seats.
    for bucket in 0..4 {
        out.sold[bucket] = (flight.sold[bucket] * n).floor() as u32;
    }
    out.business_sold = ((flight.business * n).floor() as u32).min(out.sold_total());

    let mut shows = 0u32;
    let mut variance_per_flight = 0.0;
    for bucket in 0..4 {
        let sold = f64::from(out.sold[bucket]);
        let rate = rules.no_show_rate[bucket];
        let mean = sold * rate;
        let sd = libm::sqrt(sold * rate * (1.0 - rate));
        let z = deviate();
        let drawn = (mean + sd * z).round().clamp(0.0, sold);
        out.no_shows[bucket] = drawn as u32;
        shows += out.sold[bucket] - out.no_shows[bucket];
        variance_per_flight += flight.sold[bucket] * rate * (1.0 - rate);
    }

    let capacity = seats.saturating_mul(departures);
    if departures > 0 {
        let mean_shows = f64::from(shows) / n;
        let excess = expected_excess(mean_shows, libm::sqrt(variance_per_flight), f64::from(seats));
        out.denied = ((excess * n).round() as u32).min(shows);
    }
    out.denied = out.denied.max(shows.saturating_sub(capacity));
    out.boarded = shows - out.denied;

    for (bucket, &fare) in fares_cents.iter().enumerate() {
        let mut revenue = i64::from(out.sold[bucket]) * fare;
        if rules.refundable[bucket] {
            revenue -= i64::from(out.no_shows[bucket]) * fare;
        }
        out.bucket_revenue_cents[bucket] = revenue;
        out.ticket_revenue_cents += revenue;
    }
    out
}

/// Sales of one premium cabin (first, business or premium economy) of one
/// service in a month.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PremiumSales {
    /// Passengers flown per bucket: discount, full. First class sells only
    /// the full bucket.
    pub sold: [u32; 2],
    /// Ticket revenue per bucket. Unit: cents.
    pub revenue_cents: [i64; 2],
    /// Leisure passengers who found no discount seat and did not pay the
    /// full fare; they look for a seat in the next cabin down.
    pub spilled_leisure: f64,
}

/// Splits the passengers a premium cabin accepted between its discount and
/// full buckets.
///
/// Business passengers buy the full fare. Leisure passengers buy the
/// discount bucket while it has room (`discount_share` of the cabin's
/// seats); of the rest, `leisure_upsell_rate` pay the full fare and the
/// others are spilled. With `has_discount_bucket` false (first class)
/// everyone pays the class fare.
///
/// # Arguments
/// * `accepted` - Passengers who fit the cabin this month.
/// * `seats` - Cabin seats available to this service this month.
/// * `discount_share` - The route's discount seat share, 0..=1.
/// * `class_fare_cents` - The class fare of the market.
/// * `has_discount_bucket` - Whether the cabin sells two buckets.
/// * `rules` - Premium ladder and leisure upsell rate.
///
/// # Determinism
/// No RNG; counts are floored.
pub fn sell_premium(
    accepted: SegmentDemand,
    seats: f64,
    discount_share: f64,
    class_fare_cents: i64,
    has_discount_bucket: bool,
    rules: &BookingRules,
) -> PremiumSales {
    if !has_discount_bucket {
        let sold = accepted.total().floor() as u32;
        return PremiumSales {
            sold: [0, sold],
            revenue_cents: [0, i64::from(sold) * class_fare_cents],
            spilled_leisure: 0.0,
        };
    }
    let discount = accepted.leisure.min((seats * discount_share).max(0.0));
    let upsold = (accepted.leisure - discount) * rules.leisure_upsell_rate;
    let spilled_leisure = accepted.leisure - discount - upsold;
    let sold = [discount.floor() as u32, (accepted.business + upsold).floor() as u32];
    let fare = |i: usize| (class_fare_cents as f64 * rules.premium_ladder[i]).round() as i64;
    PremiumSales {
        sold,
        revenue_cents: [i64::from(sold[0]) * fare(0), i64::from(sold[1]) * fare(1)],
        spilled_leisure,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::{Stage, stage_rng};
    use crate::rules::Rules;
    use proptest::prelude::*;

    const RULES_TOML: &str = include_str!("../../../data/rules.toml");

    fn rules() -> BookingRules {
        Rules::from_toml(RULES_TOML).unwrap().booking
    }

    fn input(business: f64, leisure: f64) -> FlightInput {
        FlightInput {
            seats: 180.0,
            overbooking: 0.03,
            protection: 0.2,
            business_demand: business,
            leisure_demand: leisure,
        }
    }

    #[test]
    fn light_demand_books_everyone() {
        let b = book_flight(&input(10.0, 60.0), &rules());
        assert!((b.business - 10.0).abs() < 1e-9);
        // Leisure passengers in the last period only buy flex at the take rate.
        assert!(b.leisure > 50.0 && b.leisure < 60.0);
    }

    #[test]
    fn protection_keeps_seats_for_late_business_demand() {
        let r = rules();
        let open = book_flight(
            &FlightInput {
                protection: 0.0,
                ..input(40.0, 400.0)
            },
            &r,
        );
        let protected = book_flight(
            &FlightInput {
                protection: 0.3,
                ..input(40.0, 400.0)
            },
            &r,
        );
        assert!(protected.business > open.business);
        assert!(protected.sold[0] + protected.sold[1] < open.sold[0] + open.sold[1]);
    }

    #[test]
    fn denied_boardings_appear_only_when_shows_exceed_seats() {
        let r = rules();
        let fares = [6000, 8000, 10000, 14000];
        let mut rng = stage_rng(1, 1, 1, Stage::Booking);
        let full = book_flight(
            &FlightInput {
                overbooking: 0.1,
                ..input(100.0, 1000.0)
            },
            &r,
        );
        let settled = settle_month(&full, 30, 180, &fares, &r, &mut rng);
        assert!(settled.denied > 0);
        assert!(settled.boarded <= 180 * 30);

        let light = book_flight(&input(5.0, 50.0), &r);
        let settled = settle_month(&light, 30, 180, &fares, &r, &mut rng);
        assert_eq!(settled.denied, 0);
    }

    proptest! {
        #[test]
        fn bookings_respect_seats_and_overbooking(
            seats in 1u32..400,
            overbooking_bp in 0u16..1000,
            protection_bp in 0u16..10000,
            business in 0.0f64..2000.0,
            leisure in 0.0f64..5000.0,
            departures in 0u32..400,
            seed in any::<u64>(),
        ) {
            let r = rules();
            let flight = FlightInput {
                seats: f64::from(seats),
                overbooking: f64::from(overbooking_bp) / 10000.0,
                protection: f64::from(protection_bp) / 10000.0,
                business_demand: business,
                leisure_demand: leisure,
            };
            let booked = book_flight(&flight, &r);
            prop_assert!(booked.total() <= flight.seats * (1.0 + flight.overbooking) + 1e-6);
            prop_assert!(booked.business <= business + 1e-6);
            prop_assert!(booked.leisure <= leisure + 1e-6);

            let mut rng = stage_rng(seed, 1, 1, Stage::Booking);
            let month = settle_month(&booked, departures, seats, &[1, 2, 3, 4], &r, &mut rng);
            let authorized = (f64::from(seats) * (1.0 + flight.overbooking) * f64::from(departures)).floor() as u32;
            prop_assert!(month.sold_total() <= authorized);
            prop_assert!(month.boarded <= seats * departures);
            prop_assert_eq!(month.boarded + month.denied + month.no_shows.iter().sum::<u32>(), month.sold_total());
        }
    }

    #[test]
    fn premium_leisure_buys_discount_seats_up_to_the_share() {
        let r = rules();
        let accepted = SegmentDemand {
            business: 20.0,
            leisure: 30.0,
        };
        let open = sell_premium(accepted, 60.0, 0.8, 100_000, true, &r);
        assert_eq!(open.sold, [30, 20]);
        assert_eq!(open.spilled_leisure, 0.0);
        let tight = sell_premium(accepted, 60.0, 0.25, 100_000, true, &r);
        // 15 discount seats; of the other 15 leisure passengers some pay full.
        assert_eq!(tight.sold[0], 15);
        let upsold = 15.0 * r.leisure_upsell_rate;
        assert_eq!(tight.sold[1], (20.0 + upsold).floor() as u32);
        assert!((tight.spilled_leisure - (15.0 - upsold)).abs() < 1e-9);
        let full = (100_000.0 * r.premium_ladder[1]).round() as i64;
        assert_eq!(tight.revenue_cents[1], i64::from(tight.sold[1]) * full);
    }

    #[test]
    fn first_class_sells_one_bucket_at_the_class_fare() {
        let r = rules();
        let accepted = SegmentDemand {
            business: 5.0,
            leisure: 3.0,
        };
        let sold = sell_premium(accepted, 8.0, 0.5, 300_000, false, &r);
        assert_eq!(sold.sold, [0, 8]);
        assert_eq!(sold.revenue_cents, [0, 8 * 300_000]);
    }
}
