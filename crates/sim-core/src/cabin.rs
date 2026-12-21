//! Cabin layouts, retrofits and aircraft configurations.
//!
//! Every aircraft has a cabin layout (a row count per class and an economy
//! legroom option) and a set of retrofits (gameplay design doc, "Fleet
//! management"). A type together with a layout and retrofits is an
//! [`AircraftConfig`]: routes are flown by configurations, and the fleet
//! counts aircraft per configuration, so two layouts of one type are two
//! separate inventories.
//!
//! Geometry: a type's seating length is
//! `ceil(seats_max / abreast_economy) * compact economy pitch`, so an
//! all-economy compact cabin holds `seats_max` seats. Each row of a class
//! takes that class's pitch (`[cabin]` in `rules.toml`); first, business and
//! premium economy pitches are fixed, economy has three legroom options.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::aircraft_type::{AircraftType, Body};
use crate::ids::AircraftTypeId;
use crate::rules::{CabinPresetRule, RetrofitRule, Rules};
use crate::world::{RouteClass, ServiceDefaults};

/// A cabin class. The order is from the most to the least expensive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum CabinClass {
    /// First class (wide bodies only).
    First,
    /// Business class.
    Business,
    /// Premium economy.
    PremiumEconomy,
    /// Economy.
    Economy,
}

impl CabinClass {
    /// All classes, most expensive first; indices match [`CabinClass::index`].
    pub const ALL: [CabinClass; 4] = [
        CabinClass::First,
        CabinClass::Business,
        CabinClass::PremiumEconomy,
        CabinClass::Economy,
    ];

    /// Position in [`CabinClass::ALL`] and in per-class arrays.
    pub fn index(self) -> usize {
        self as usize
    }
}

/// Economy legroom option.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum Legroom {
    /// Tight pitch: most seats, a little less quality.
    Compact,
    /// The usual pitch.
    #[default]
    Standard,
    /// Generous pitch: fewer seats, more quality.
    Spacious,
}

impl Legroom {
    /// Position in the per-legroom arrays of `[cabin]`.
    pub fn index(self) -> usize {
        self as usize
    }
}

/// Rows per cabin class and the economy legroom.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CabinLayout {
    /// Rows of first, business, premium economy and economy, in
    /// [`CabinClass::ALL`] order.
    pub rows: [u16; 4],
    /// Economy legroom.
    pub legroom: Legroom,
}

/// Retrofits an aircraft has. Retrofits are never removed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Retrofits {
    /// Fuel-efficient engines: less fuel burn, more range.
    pub efficient_engines: bool,
    /// Extra fuel tank: more range, slightly more fuel burn.
    pub long_range_tank: bool,
    /// Onboard internet: much more attractive to passengers, monthly fee.
    pub wifi: bool,
}

impl Retrofits {
    /// Whether every retrofit of `other` is also in `self`.
    pub fn contains(self, other: Retrofits) -> bool {
        (self.efficient_engines || !other.efficient_engines)
            && (self.long_range_tank || !other.long_range_tank)
            && (self.wifi || !other.wifi)
    }

    /// Retrofits in `self` that `before` does not have.
    pub fn added_to(self, before: Retrofits) -> Retrofits {
        Retrofits {
            efficient_engines: self.efficient_engines && !before.efficient_engines,
            long_range_tank: self.long_range_tank && !before.long_range_tank,
            wifi: self.wifi && !before.wifi,
        }
    }

    /// Whether there is no retrofit.
    pub fn is_empty(self) -> bool {
        self == Retrofits::default()
    }

    /// The rules of each retrofit present, in a fixed order.
    fn present(self, rules: &Rules) -> impl Iterator<Item = &RetrofitRule> {
        let r = &rules.retrofit;
        [
            (self.efficient_engines, &r.efficient_engines),
            (self.long_range_tank, &r.long_range_tank),
            (self.wifi, &r.wifi),
        ]
        .into_iter()
        .filter_map(|(on, rule)| on.then_some(rule))
    }
}

/// A type with a cabin layout and retrofits: the unit routes are flown by
/// and the fleet is counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AircraftConfig {
    /// The type.
    pub aircraft_type: AircraftTypeId,
    /// The cabin layout.
    pub cabin: CabinLayout,
    /// The retrofits.
    pub retrofits: Retrofits,
}

/// What a layout preset is made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum LayoutPurpose {
    /// Business trunk routes: more premium seats.
    Business,
    /// Leisure routes: more economy seats.
    Leisure,
}

/// One of the six cabin layout presets: a purpose and a route class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct LayoutPreset {
    /// Business or leisure.
    pub purpose: LayoutPurpose,
    /// Regional, continental or long haul.
    pub route_class: RouteClass,
}

impl LayoutPreset {
    /// All presets: business first, then leisure, each from short to long.
    pub const ALL: [LayoutPreset; 6] = [
        LayoutPreset::new(LayoutPurpose::Business, RouteClass::Regional),
        LayoutPreset::new(LayoutPurpose::Business, RouteClass::Continental),
        LayoutPreset::new(LayoutPurpose::Business, RouteClass::LongHaul),
        LayoutPreset::new(LayoutPurpose::Leisure, RouteClass::Regional),
        LayoutPreset::new(LayoutPurpose::Leisure, RouteClass::Continental),
        LayoutPreset::new(LayoutPurpose::Leisure, RouteClass::LongHaul),
    ];

    /// A preset.
    pub const fn new(purpose: LayoutPurpose, route_class: RouteClass) -> LayoutPreset {
        LayoutPreset { purpose, route_class }
    }

    fn rule(self, rules: &Rules) -> &CabinPresetRule {
        let p = &rules.cabin.presets;
        match (self.purpose, self.route_class) {
            (LayoutPurpose::Business, RouteClass::Regional) => &p.business_regional,
            (LayoutPurpose::Business, RouteClass::Continental) => &p.business_continental,
            (LayoutPurpose::Business, RouteClass::LongHaul) => &p.business_long_haul,
            (LayoutPurpose::Leisure, RouteClass::Regional) => &p.leisure_regional,
            (LayoutPurpose::Leisure, RouteClass::Continental) => &p.leisure_continental,
            (LayoutPurpose::Leisure, RouteClass::LongHaul) => &p.leisure_long_haul,
        }
    }
}

/// Why a cabin layout does not fit a type.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CabinError {
    /// A first class on a narrow body.
    #[error("narrow bodies have no first class")]
    FirstOnNarrowBody,
    /// The rows take more length than the cabin has.
    #[error("the rows need {used_in} in of cabin but it has {length_in} in")]
    TooLong {
        /// Length the rows take. Unit: inches.
        used_in: u32,
        /// Seating length of the type. Unit: inches.
        length_in: u32,
    },
    /// More seats than the exit limit allows.
    #[error("{seats} seats exceed the limit of {max}")]
    TooManySeats {
        /// Seats of the layout.
        seats: u32,
        /// The type's limit.
        max: u32,
    },
    /// A layout without any seat.
    #[error("the cabin has no seats")]
    NoSeats,
}

/// Seat pitch of a class on a type. Unit: inches.
pub fn pitch_in(aircraft_type: &AircraftType, class: CabinClass, legroom: Legroom, rules: &Rules) -> u32 {
    let c = &rules.cabin;
    let wide = aircraft_type.body == Body::Wide;
    match class {
        CabinClass::First => c.first_pitch_in,
        CabinClass::Business if wide => c.business_pitch_wide_in,
        CabinClass::Business => c.business_pitch_narrow_in,
        CabinClass::PremiumEconomy if wide => c.premium_economy_pitch_wide_in,
        CabinClass::PremiumEconomy => c.premium_economy_pitch_narrow_in,
        CabinClass::Economy => c.economy_pitch(legroom),
    }
}

/// Seating length of a type: all-economy at compact legroom holds `seats_max`. Unit: inches.
pub fn seating_length_in(aircraft_type: &AircraftType, rules: &Rules) -> u32 {
    aircraft_type.seats_max.div_ceil(aircraft_type.abreast_economy.max(1)) * rules.cabin.economy_pitch(Legroom::Compact)
}

/// Length the rows of a layout take. Unit: inches.
pub fn used_length_in(aircraft_type: &AircraftType, layout: &CabinLayout, rules: &Rules) -> u32 {
    CabinClass::ALL
        .iter()
        .map(|&c| u32::from(layout.rows[c.index()]) * pitch_in(aircraft_type, c, layout.legroom, rules))
        .sum()
}

/// Seats per class of a layout, in [`CabinClass::ALL`] order.
pub fn seats(aircraft_type: &AircraftType, layout: &CabinLayout) -> [u32; 4] {
    CabinClass::ALL.map(|c| u32::from(layout.rows[c.index()]) * aircraft_type.abreast(c))
}

/// All seats of a layout.
pub fn total_seats(aircraft_type: &AircraftType, layout: &CabinLayout) -> u32 {
    seats(aircraft_type, layout).iter().sum()
}

/// Checks that a layout fits a type.
///
/// # Errors
/// The first [`CabinError`]: first class on a narrow body, rows longer than
/// the seating length, more seats than `seats_max`, or no seats at all.
pub fn check_layout(aircraft_type: &AircraftType, layout: &CabinLayout, rules: &Rules) -> Result<(), CabinError> {
    if aircraft_type.abreast_first == 0 && layout.rows[CabinClass::First.index()] > 0 {
        return Err(CabinError::FirstOnNarrowBody);
    }
    let (used_in, length_in) = (
        used_length_in(aircraft_type, layout, rules),
        seating_length_in(aircraft_type, rules),
    );
    if used_in > length_in {
        return Err(CabinError::TooLong { used_in, length_in });
    }
    let seats = total_seats(aircraft_type, layout);
    if seats == 0 {
        return Err(CabinError::NoSeats);
    }
    if seats > aircraft_type.seats_max {
        return Err(CabinError::TooManySeats {
            seats,
            max: aircraft_type.seats_max,
        });
    }
    Ok(())
}

/// The layout a preset gives a type.
///
/// First, business and premium economy get their share of the seating
/// length, rounded down to whole rows; economy fills the rest at the
/// preset's legroom, never above `seats_max` seats.
///
/// # Determinism
/// Float shares are floored to whole rows immediately.
pub fn preset_layout(aircraft_type: &AircraftType, preset: LayoutPreset, rules: &Rules) -> CabinLayout {
    let rule = preset.rule(rules);
    let shares = match aircraft_type.body {
        Body::Narrow => rule.narrow,
        Body::Wide => rule.wide,
    };
    let length = seating_length_in(aircraft_type, rules);
    let mut layout = CabinLayout {
        rows: [0; 4],
        legroom: rule.legroom,
    };
    for class in [CabinClass::First, CabinClass::Business, CabinClass::PremiumEconomy] {
        if aircraft_type.abreast(class) == 0 {
            continue;
        }
        let pitch = pitch_in(aircraft_type, class, rule.legroom, rules);
        layout.rows[class.index()] = (shares[class.index()] * f64::from(length) / f64::from(pitch)).floor() as u16;
    }
    fill_economy(aircraft_type, &mut layout, rules);
    layout
}

/// Sets the economy rows of a layout to fill the remaining seating length,
/// capped by the type's seat limit.
pub fn fill_economy(aircraft_type: &AircraftType, layout: &mut CabinLayout, rules: &Rules) {
    let y = CabinClass::Economy.index();
    layout.rows[y] = 0;
    let free = seating_length_in(aircraft_type, rules).saturating_sub(used_length_in(aircraft_type, layout, rules));
    let mut rows = free / pitch_in(aircraft_type, CabinClass::Economy, layout.legroom, rules);
    let premium_seats = total_seats(aircraft_type, layout);
    let abreast = aircraft_type.abreast_economy.max(1);
    rows = rows.min(aircraft_type.seats_max.saturating_sub(premium_seats) / abreast);
    layout.rows[y] = rows as u16;
}

/// The reference layout of a type: economy only at standard legroom. The
/// balance targets of the gameplay design are defined for it, since it
/// matches the single-class layouts they were tuned on.
pub fn reference_layout(aircraft_type: &AircraftType, rules: &Rules) -> CabinLayout {
    let mut layout = CabinLayout {
        rows: [0; 4],
        legroom: Legroom::Standard,
    };
    fill_economy(aircraft_type, &mut layout, rules);
    layout
}

/// A typical route length for a type: regional, continental or long haul
/// by its range. Unit: km.
pub fn typical_stage_km(aircraft_type: &AircraftType) -> u32 {
    match aircraft_type.range_km {
        0..3000 => 450,
        3000..9000 => 1200,
        _ => 7000,
    }
}

/// The preset suggested for a type: the route class of its typical stage
/// length, for business routes unless the airline's default service for that
/// class scores below `[service] leisure_layout_below_score`. The airline's
/// own presets count as the standard preset here.
pub fn suggested_preset(aircraft_type: &AircraftType, defaults: &ServiceDefaults, rules: &Rules) -> LayoutPreset {
    let class = RouteClass::of(typical_stage_km(aircraft_type), &rules.service.route_class);
    let score = rules.service.builtin_effect(defaults.preset(class)).score;
    let purpose = if score < rules.service.leisure_layout_below_score {
        LayoutPurpose::Leisure
    } else {
        LayoutPurpose::Business
    };
    LayoutPreset::new(purpose, class)
}

/// Range of a type with retrofits, rounded down. Unit: km.
pub fn range_km(aircraft_type: &AircraftType, retrofits: Retrofits, rules: &Rules) -> u32 {
    let factor: f64 = retrofits.present(rules).map(|r| r.range_factor).product();
    (f64::from(aircraft_type.range_km) * factor).floor() as u32
}

/// Fuel burn multiplier of a set of retrofits.
pub fn fuel_burn_factor(retrofits: Retrofits, rules: &Rules) -> f64 {
    retrofits.present(rules).map(|r| r.fuel_burn_factor).product()
}

/// Quality added to a flight by a set of retrofits (0..1 scale).
pub fn quality_bonus(retrofits: Retrofits, rules: &Rules) -> f64 {
    retrofits.present(rules).map(|r| r.quality_bonus).sum()
}

/// One-off price of fitting retrofits to an aircraft of a type. Unit: cents.
pub fn retrofit_price_cents(aircraft_type: &AircraftType, retrofits: Retrofits, rules: &Rules) -> i64 {
    retrofits
        .present(rules)
        .map(|r| (aircraft_type.list_price_cents as f64 * r.price_share).round() as i64 + r.price_cents)
        .sum()
}

/// Monthly fee of a set of retrofits. Unit: cents.
pub fn retrofit_monthly_cents(retrofits: Retrofits, rules: &Rules) -> i64 {
    retrofits.present(rules).map(|r| r.monthly_cents).sum()
}

/// Cost of refitting an aircraft's cabin with a new layout: a price per seat
/// of the new layout. Unit: cents.
pub fn refit_price_cents(aircraft_type: &AircraftType, layout: &CabinLayout, rules: &Rules) -> i64 {
    i64::from(total_seats(aircraft_type, layout)) * rules.cabin.refit_cents_per_seat
}

/// Quality of a configuration's economy product and retrofits (0..1 scale),
/// added to the airline's route quality for the flights it flies.
pub fn config_quality(config: &AircraftConfig, rules: &Rules) -> f64 {
    rules.cabin.economy_legroom_quality[config.cabin.legroom.index()] + quality_bonus(config.retrofits, rules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aircraft_type::tests::{narrowbody, widebody};

    const RULES_TOML: &str = include_str!("../../../data/rules.toml");

    fn rules() -> Rules {
        Rules::from_toml(RULES_TOML).unwrap()
    }

    #[test]
    fn all_economy_compact_holds_seats_max() {
        let rules = rules();
        let t = narrowbody();
        let mut layout = CabinLayout {
            rows: [0; 4],
            legroom: Legroom::Compact,
        };
        fill_economy(&t, &mut layout, &rules);
        assert_eq!(total_seats(&t, &layout), 186);
        assert_eq!(check_layout(&t, &layout, &rules), Ok(()));
    }

    #[test]
    fn every_preset_fits_both_bodies() {
        let rules = rules();
        for t in [narrowbody(), widebody()] {
            for preset in LayoutPreset::ALL {
                let layout = preset_layout(&t, preset, &rules);
                assert_eq!(
                    check_layout(&t, &layout, &rules),
                    Ok(()),
                    "{preset:?} on {}",
                    t.type_code
                );
            }
        }
    }

    #[test]
    fn business_presets_have_premium_seats_and_fewer_seats() {
        let rules = rules();
        let t = widebody();
        let business = preset_layout(
            &t,
            LayoutPreset::new(LayoutPurpose::Business, RouteClass::LongHaul),
            &rules,
        );
        let leisure = preset_layout(
            &t,
            LayoutPreset::new(LayoutPurpose::Leisure, RouteClass::Regional),
            &rules,
        );
        assert!(business.rows[CabinClass::Business.index()] > 0);
        assert!(total_seats(&t, &business) < total_seats(&t, &leisure));
    }

    #[test]
    fn rejects_first_class_on_narrow_bodies_and_overlong_cabins() {
        let rules = rules();
        let t = narrowbody();
        let first = CabinLayout {
            rows: [1, 0, 0, 10],
            legroom: Legroom::Standard,
        };
        assert_eq!(check_layout(&t, &first, &rules), Err(CabinError::FirstOnNarrowBody));
        let long = CabinLayout {
            rows: [0, 30, 0, 10],
            legroom: Legroom::Standard,
        };
        assert!(matches!(
            check_layout(&t, &long, &rules),
            Err(CabinError::TooLong { .. })
        ));
    }

    #[test]
    fn retrofits_change_range_and_burn() {
        let rules = rules();
        let t = narrowbody();
        let all = Retrofits {
            efficient_engines: true,
            long_range_tank: true,
            wifi: true,
        };
        assert!(range_km(&t, all, &rules) > t.range_km);
        assert!(fuel_burn_factor(all, &rules) < 1.0);
        assert!(quality_bonus(all, &rules) > 0.0);
        assert!(all.contains(Retrofits::default()));
        assert_eq!(all.added_to(all), Retrofits::default());
    }
}
