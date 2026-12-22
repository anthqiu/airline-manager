//! Market share between airlines (turn pipeline stage 7, first half).
//!
//! Each passenger segment splits a market's demand with a multinomial logit
//! (gameplay design doc, "Route planning and demand model"):
//!
//! ```text
//! U_i = a * ln(F_i) + b * Q_i - c * (p_i / p0) - h * T_i + w * W_i + l * L_i
//! share_i = exp(U_i) / (exp(U_0) + sum_j exp(U_j))
//! ```
//!
//! `F` is weekly frequency, `Q` quality (0..1), `p / p0` the perceived fare
//! relative to the reference fare, `T` trip time in hours, `W` the airline's
//! brand awareness in the origin city and `L` its lounge at the departure
//! airport (see [`crate::property`]). Option 0 is the
//! outside option: carriers and transport modes the game does not model. Its
//! frequency grows with the size of the market, so a small airline captures a
//! big share of a thin market but only a slice of a busy one.

use crate::demand::SegmentDemand;
use crate::rules::{Rules, SegmentShareRules};

/// What one airline offers in one market this month.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Offer {
    /// Departures per week in the market's direction.
    pub weekly_frequency: f64,
    /// Airline quality on a 0..1 scale.
    pub quality: f64,
    /// Perceived fare over reference fare, per segment.
    pub fare_ratio: SegmentDemand,
    /// Door-to-door trip time. Unit: hours.
    pub trip_hours: f64,
    /// Brand awareness in the market's origin city, 0..1.
    pub awareness: f64,
    /// Share of departures (weighted) whose passengers can use a lounge, 0..1.
    pub lounge: f64,
}

/// Result of [`allocate`].
#[derive(Debug, Clone, PartialEq)]
pub struct Allocation {
    /// Passengers won by each offer, in the order the offers were given.
    pub per_offer: Vec<SegmentDemand>,
    /// Passengers who chose the outside option.
    pub outside: SegmentDemand,
}

/// Weekly frequency of the outside option in a market of `market_total` passengers per month.
pub fn outside_frequency(market_total: f64, rules: &Rules) -> f64 {
    let o = &rules.outside_option;
    // 365 / 12 / 7 weeks per month.
    let weeks_per_month = 365.0 / 84.0;
    (market_total * o.coverage / (o.seats_per_departure * weeks_per_month)).max(o.min_weekly_frequency)
}

fn utility(coefficients: &SegmentShareRules, frequency_exponent: f64, offer: &Offer, fare_ratio: f64) -> f64 {
    frequency_exponent * libm::log(offer.weekly_frequency.max(1e-9)) + coefficients.quality * offer.quality
        - coefficients.price * fare_ratio
        - coefficients.time_per_hour * offer.trip_hours
        + coefficients.awareness * offer.awareness
        + coefficients.lounge * offer.lounge
}

/// Splits one segment between the offers and the outside option.
///
/// Returns each offer's share followed by the outside share; they sum to 1.
///
/// # Determinism
/// Uses `libm::exp` and `libm::log`. Utilities are shifted by their maximum
/// before exponentiation, so large values cannot overflow.
pub fn segment_shares(
    coefficients: &SegmentShareRules,
    frequency_exponent: f64,
    offers: &[(Offer, f64)],
    outside: (Offer, f64),
) -> Vec<f64> {
    let utilities: Vec<f64> = offers
        .iter()
        .chain(std::iter::once(&outside))
        .map(|(offer, ratio)| utility(coefficients, frequency_exponent, offer, *ratio))
        .collect();
    let max = utilities.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let weights: Vec<f64> = utilities.iter().map(|u| libm::exp(u - max)).collect();
    let total: f64 = weights.iter().sum();
    weights.iter().map(|w| w / total).collect()
}

/// Allocates a market's demand between airlines and the outside option.
///
/// # Arguments
/// * `demand` - The market's demand this month (after the price term).
/// * `offers` - One entry per airline route serving the market, in a stable order.
/// * `direct_block_hours` - Block time of a direct flight, for the outside option's trip time.
/// * `rules` - Logit coefficients and outside-option settings.
///
/// # Returns
/// Passengers per offer and for the outside option. Each segment's parts sum
/// to the segment's demand.
pub fn allocate(demand: SegmentDemand, offers: &[Offer], direct_block_hours: f64, rules: &Rules) -> Allocation {
    let o = &rules.outside_option;
    let outside = Offer {
        weekly_frequency: outside_frequency(demand.total(), rules),
        quality: o.quality,
        fare_ratio: SegmentDemand {
            business: o.business_fare_ratio,
            leisure: o.leisure_fare_ratio,
        },
        trip_hours: direct_block_hours * o.time_factor,
        awareness: 0.0,
        lounge: 0.0,
    };
    let a = rules.share.frequency_exponent;
    let split = |coefficients: &SegmentShareRules, pick: fn(&SegmentDemand) -> f64| {
        let with_ratio: Vec<(Offer, f64)> = offers.iter().map(|x| (*x, pick(&x.fare_ratio))).collect();
        segment_shares(coefficients, a, &with_ratio, (outside, pick(&outside.fare_ratio)))
    };
    let business = split(&rules.share.business, |d| d.business);
    let leisure = split(&rules.share.leisure, |d| d.leisure);
    let n = offers.len();
    let per_offer = (0..n)
        .map(|i| SegmentDemand {
            business: demand.business * business[i],
            leisure: demand.leisure * leisure[i],
        })
        .collect();
    Allocation {
        per_offer,
        outside: SegmentDemand {
            business: demand.business * business[n],
            leisure: demand.leisure * leisure[n],
        },
    }
}

/// Fare ratio a market's total demand responds to.
///
/// Averages the perceived fares of all offers and the outside option, weighted
/// by `frequency^a` (not by share, which itself depends on fares). With no
/// offers this is the outside option's ratio.
pub fn average_fare_ratio(offers: &[Offer], market_total_estimate: f64, rules: &Rules) -> SegmentDemand {
    let a = rules.share.frequency_exponent;
    let o = &rules.outside_option;
    let outside_weight = libm::pow(outside_frequency(market_total_estimate, rules), a);
    let mut weight_sum = outside_weight;
    let mut business = outside_weight * o.business_fare_ratio;
    let mut leisure = outside_weight * o.leisure_fare_ratio;
    for offer in offers {
        let w = libm::pow(offer.weekly_frequency.max(0.0), a);
        weight_sum += w;
        business += w * offer.fare_ratio.business;
        leisure += w * offer.fare_ratio.leisure;
    }
    SegmentDemand {
        business: business / weight_sum,
        leisure: leisure / weight_sum,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES_TOML: &str = include_str!("../../../data/rules.toml");

    fn offer(weekly_frequency: f64, fare: f64) -> Offer {
        Offer {
            weekly_frequency,
            quality: 0.6,
            fare_ratio: SegmentDemand {
                business: fare,
                leisure: fare * 0.8,
            },
            trip_hours: 2.0,
            awareness: 0.0,
            lounge: 0.0,
        }
    }

    #[test]
    fn awareness_and_lounges_win_passengers() {
        let rules = Rules::from_toml(RULES_TOML).expect("rules parse");
        let demand = SegmentDemand {
            business: 1000.0,
            leisure: 1000.0,
        };
        let plain = offer(14.0, 1.0);
        let marketed = Offer {
            awareness: 0.8,
            lounge: 1.0,
            ..plain
        };
        let result = allocate(demand, &[plain, marketed], 2.0, &rules);
        assert!(result.per_offer[1].business > result.per_offer[0].business);
        assert!(result.per_offer[1].leisure > result.per_offer[0].leisure);
    }

    #[test]
    fn shares_sum_to_demand() {
        let rules = Rules::from_toml(RULES_TOML).unwrap();
        let demand = SegmentDemand {
            business: 1000.0,
            leisure: 3000.0,
        };
        let allocation = allocate(demand, &[offer(7.0, 1.0), offer(14.0, 0.9)], 2.0, &rules);
        let business: f64 = allocation.per_offer.iter().map(|d| d.business).sum::<f64>() + allocation.outside.business;
        let leisure: f64 = allocation.per_offer.iter().map(|d| d.leisure).sum::<f64>() + allocation.outside.leisure;
        assert!((business - 1000.0).abs() < 1e-9);
        assert!((leisure - 3000.0).abs() < 1e-9);
    }

    #[test]
    fn more_frequency_and_lower_fares_win_share() {
        let rules = Rules::from_toml(RULES_TOML).unwrap();
        let demand = SegmentDemand {
            business: 1000.0,
            leisure: 3000.0,
        };
        let base = allocate(demand, &[offer(7.0, 1.0)], 2.0, &rules).per_offer[0];
        let more = allocate(demand, &[offer(14.0, 1.0)], 2.0, &rules).per_offer[0];
        let cheaper = allocate(demand, &[offer(7.0, 0.8)], 2.0, &rules).per_offer[0];
        assert!(more.total() > base.total());
        assert!(cheaper.leisure > base.leisure);
    }

    #[test]
    fn thin_markets_are_easier_to_win() {
        let rules = Rules::from_toml(RULES_TOML).unwrap();
        let thin = SegmentDemand {
            business: 100.0,
            leisure: 300.0,
        };
        let busy = thin.scaled(100.0);
        let share = |d: SegmentDemand| allocate(d, &[offer(7.0, 1.0)], 2.0, &rules).per_offer[0].total() / d.total();
        assert!(share(thin) > share(busy));
    }
}
