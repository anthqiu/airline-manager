//! Service items and service presets (gameplay design doc, "Service level
//! and automation").
//!
//! Service is built from items (catering, checked bags, seat selection, ...),
//! each offered at one of several levels listed in `[service]` of
//! `rules.toml`. A preset picks one level per item; its [`ServiceEffect`] is
//! the base product plus each chosen level. Every route flies one preset of
//! its airline: the effect sets the route's service score (stage 6, demand
//! and share) and its per-passenger service cost and ancillary revenue
//! (stage 9, finance).
//!
//! Every airline has the three built-in presets of `[service.presets]`
//! ([`ServicePresetId::LOW_COST`] and friends) and may edit them or make its
//! own; an airline only stores the presets it changed or made
//! ([`Airline::service_presets`]).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ids::{AirlineId, ServicePresetId};
use crate::world::{Airline, World};

/// Service rules (`[service]` in `rules.toml`).
#[allow(missing_docs)] // Fields mirror `rules.toml`, where each key is documented.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceRules {
    pub leisure_layout_below_score: u16,
    pub max_presets: u16,
    pub max_name_chars: u16,
    pub base: ServiceEffect,
    pub items: Vec<ServiceItem>,
    pub presets: BuiltinPresets,
    pub route_class: crate::rules::RouteClassRules,
}

/// The levels of the built-in presets (`[service.presets]`): item key to level key.
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuiltinPresets {
    pub low_cost: ServiceLevels,
    pub standard: ServiceLevels,
    pub premium: ServiceLevels,
}

/// Chosen level of each service item: item key to level key. Items left out
/// use their first level.
pub type ServiceLevels = BTreeMap<String, String>;

/// One service item and the levels it is offered at (`[[service.items]]`).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(deny_unknown_fields)]
pub struct ServiceItem {
    /// Stable key, used in presets, saves and translations.
    pub key: String,
    /// Levels from the most basic up; the first adds nothing to the base.
    pub levels: Vec<ServiceLevel>,
}

/// One level of a service item: what it adds to the base product.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export, rename_all = "camelCase"))]
#[serde(deny_unknown_fields, rename_all(serialize = "camelCase"))]
pub struct ServiceLevel {
    /// Stable key, unique within the item.
    pub key: String,
    /// Service score added. Unit: per mille.
    pub score: i16,
    /// Service cost added per passenger. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub service_cents_per_passenger: i64,
    /// Ancillary revenue added per passenger; negative when the level gives
    /// away something otherwise sold. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub ancillary_cents_per_passenger: i64,
}

/// What a service preset does to a route: its score, cost and extra revenue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export, rename_all = "camelCase"))]
#[serde(deny_unknown_fields, rename_all(serialize = "camelCase"))]
pub struct ServiceEffect {
    /// Service score before the airline's penalties, 0..=1000 (per mille).
    pub score: u16,
    /// Catering and cabin service cost per economy passenger; premium cabins
    /// cost `[cabin] service_cost_multiplier` times this. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub service_cents_per_passenger: i64,
    /// Ancillary revenue per economy passenger. Unit: cents.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub ancillary_cents_per_passenger: i64,
}

/// A service preset an airline edited or made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServicePresetDef {
    /// ID within the airline; below [`ServicePresetId::FIRST_CUSTOM`] for an
    /// edited built-in preset.
    pub id: ServicePresetId,
    /// Name the player gave it; empty for a built-in preset, which the UI
    /// names in the player's language.
    pub name: String,
    /// Chosen level of each item.
    pub levels: ServiceLevels,
}

/// Why a set of service levels is not valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LevelsError {
    /// No item has this key.
    UnknownItem(String),
    /// The item has no level with this key.
    UnknownLevel {
        /// Item key.
        item: String,
        /// Level key.
        level: String,
    },
}

impl ServiceRules {
    /// The levels of a built-in preset, or `None` for another ID.
    pub fn builtin_levels(&self, id: ServicePresetId) -> Option<&ServiceLevels> {
        match id {
            ServicePresetId::LOW_COST => Some(&self.presets.low_cost),
            ServicePresetId::STANDARD => Some(&self.presets.standard),
            ServicePresetId::PREMIUM => Some(&self.presets.premium),
            _ => None,
        }
    }

    /// The effect of a built-in preset as the rules define it; any other ID
    /// gives the standard preset. For a route, use [`Airline::service_effect`],
    /// which sees the airline's edits.
    pub fn builtin_effect(&self, id: ServicePresetId) -> ServiceEffect {
        let levels = self.builtin_levels(id).unwrap_or(&self.presets.standard);
        self.effect(levels)
    }

    /// The effect of a set of levels: the base plus each item's chosen level,
    /// clamped to score 0..=1000 and costs and revenue >= 0. Unknown items
    /// and levels count as the item's first level.
    pub fn effect(&self, levels: &ServiceLevels) -> ServiceEffect {
        let mut score = i32::from(self.base.score);
        let mut cost = self.base.service_cents_per_passenger;
        let mut ancillary = self.base.ancillary_cents_per_passenger;
        for item in &self.items {
            let chosen = levels
                .get(&item.key)
                .and_then(|key| item.levels.iter().find(|l| &l.key == key))
                .or(item.levels.first());
            if let Some(level) = chosen {
                score += i32::from(level.score);
                cost += level.service_cents_per_passenger;
                ancillary += level.ancillary_cents_per_passenger;
            }
        }
        ServiceEffect {
            score: score.clamp(0, 1000) as u16,
            service_cents_per_passenger: cost.max(0),
            ancillary_cents_per_passenger: ancillary.max(0),
        }
    }

    /// Checks that every item and level of `levels` exists.
    ///
    /// # Errors
    /// The first unknown item or level, in key order.
    pub fn check_levels(&self, levels: &ServiceLevels) -> Result<(), LevelsError> {
        for (item_key, level_key) in levels {
            let item = self
                .items
                .iter()
                .find(|i| &i.key == item_key)
                .ok_or_else(|| LevelsError::UnknownItem(item_key.clone()))?;
            if !item.levels.iter().any(|l| &l.key == level_key) {
                return Err(LevelsError::UnknownLevel {
                    item: item_key.clone(),
                    level: level_key.clone(),
                });
            }
        }
        Ok(())
    }
}

impl Airline {
    /// The airline's own version of a preset: its edit or custom preset, if any.
    pub fn own_service_preset(&self, id: ServicePresetId) -> Option<&ServicePresetDef> {
        self.service_presets.iter().find(|p| p.id == id)
    }

    /// Whether the airline has this preset (a built-in one or one it made).
    pub fn has_service_preset(&self, id: ServicePresetId) -> bool {
        id.is_builtin() || self.own_service_preset(id).is_some()
    }

    /// The levels of one of the airline's presets: its edit if it made one,
    /// else the built-in levels; `None` for an unknown custom ID.
    pub fn service_levels<'a>(&'a self, id: ServicePresetId, rules: &'a ServiceRules) -> Option<&'a ServiceLevels> {
        self.own_service_preset(id)
            .map(|p| &p.levels)
            .or_else(|| rules.builtin_levels(id))
    }

    /// The effect of one of the airline's presets. An unknown ID (which
    /// command validation prevents) gives the standard preset.
    pub fn service_effect(&self, id: ServicePresetId, rules: &ServiceRules) -> ServiceEffect {
        let levels = self
            .service_levels(id, rules)
            .or_else(|| self.service_levels(ServicePresetId::STANDARD, rules))
            .unwrap_or(&rules.presets.standard);
        rules.effect(levels)
    }

    /// Every preset of the airline in ID order: the three built-in ones
    /// (edited or not), then its own.
    pub fn service_preset_ids(&self) -> Vec<ServicePresetId> {
        let mut ids = vec![
            ServicePresetId::LOW_COST,
            ServicePresetId::STANDARD,
            ServicePresetId::PREMIUM,
        ];
        ids.extend(self.service_presets.iter().map(|p| p.id).filter(|id| !id.is_builtin()));
        ids.sort();
        ids.dedup();
        ids
    }

    /// The ID a new custom preset gets: one past the highest in use.
    pub fn next_service_preset_id(&self) -> ServicePresetId {
        let highest = self
            .service_presets
            .iter()
            .map(|p| p.id.0)
            .max()
            .unwrap_or(0)
            .max(ServicePresetId::FIRST_CUSTOM.0 - 1);
        ServicePresetId(highest + 1)
    }
}

/// One preset on the Service screen.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ServicePresetRow {
    /// The preset.
    pub id: ServicePresetId,
    /// Key of a built-in preset (`low_cost`, `standard`, `premium`) for the
    /// UI to translate; `None` for the airline's own.
    pub builtin: Option<String>,
    /// Name of the airline's own preset; empty for a built-in one.
    pub name: String,
    /// Whether this built-in preset differs from the rules' version.
    pub is_edited: bool,
    /// Chosen level of every item, in item order (first level when unset).
    pub levels: ServiceLevels,
    /// Score, cost and extra revenue of the preset.
    pub effect: ServiceEffect,
    /// Open routes flying the preset.
    pub routes: u32,
    /// Route classes whose new routes get this preset.
    pub default_for: Vec<crate::world::RouteClass>,
}

/// The Service screen: the items on offer and the airline's presets.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ServiceOverview {
    /// Score, cost and revenue of the product with every item at its first level.
    pub base: ServiceEffect,
    /// The items and their levels, in rules order.
    pub items: Vec<ServiceItem>,
    /// The airline's presets, in ID order.
    pub presets: Vec<ServicePresetRow>,
    /// Most presets the airline may have, built-in ones included.
    pub max_presets: u16,
    /// Longest preset name. Unit: characters.
    pub max_name_chars: u16,
}

/// Builds the Service screen for one airline.
///
/// # Returns
/// `None` when the airline does not exist.
pub fn service_overview(world: &World, rules: &ServiceRules, viewer: AirlineId) -> Option<ServiceOverview> {
    let airline = world.airline(viewer)?;
    let routes = world.open_routes(viewer).collect::<Vec<_>>();
    let presets = airline
        .service_preset_ids()
        .into_iter()
        .map(|id| {
            let own = airline.own_service_preset(id);
            let stored = airline.service_levels(id, rules).cloned().unwrap_or_default();
            let levels: ServiceLevels = rules
                .items
                .iter()
                .filter_map(|item| {
                    let chosen = stored
                        .get(&item.key)
                        .filter(|k| item.levels.iter().any(|l| &l.key == *k))
                        .or(item.levels.first().map(|l| &l.key))?;
                    Some((item.key.clone(), chosen.clone()))
                })
                .collect();
            let is_edited = own.is_some() && rules.builtin_levels(id).is_some_and(|b| normalise(b, rules) != levels);
            let default_for = [
                crate::world::RouteClass::Regional,
                crate::world::RouteClass::Continental,
                crate::world::RouteClass::LongHaul,
            ]
            .into_iter()
            .filter(|&c| airline.service_defaults.preset(c) == id)
            .collect();
            ServicePresetRow {
                id,
                builtin: id.builtin_key().map(str::to_owned),
                name: own.map(|p| p.name.clone()).unwrap_or_default(),
                is_edited,
                effect: rules.effect(&levels),
                levels,
                routes: routes.iter().filter(|r| r.service_preset == id).count() as u32,
                default_for,
            }
        })
        .collect();
    Some(ServiceOverview {
        base: rules.base,
        items: rules.items.clone(),
        presets,
        max_presets: rules.max_presets,
        max_name_chars: rules.max_name_chars,
    })
}

/// `levels` with every item spelled out, its first level when unset.
fn normalise(levels: &ServiceLevels, rules: &ServiceRules) -> ServiceLevels {
    rules
        .items
        .iter()
        .filter_map(|item| {
            let chosen = levels.get(&item.key).or(item.levels.first().map(|l| &l.key))?;
            Some((item.key.clone(), chosen.clone()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::ids::ServicePresetId;
    use crate::rules::Rules;

    const RULES_TOML: &str = include_str!("../../../data/rules.toml");

    /// The built-in presets keep the numbers of the old fixed presets, so
    /// splitting service into items does not change the balance.
    #[test]
    fn builtin_presets_match_the_old_fixed_presets() {
        let rules = Rules::from_toml(RULES_TOML).unwrap();
        let s = &rules.service;
        let low = s.builtin_effect(ServicePresetId::LOW_COST);
        let standard = s.builtin_effect(ServicePresetId::STANDARD);
        let premium = s.builtin_effect(ServicePresetId::PREMIUM);
        assert_eq!(
            (
                low.score,
                low.service_cents_per_passenger,
                low.ancillary_cents_per_passenger
            ),
            (450, 300, 1800)
        );
        assert_eq!(
            (
                standard.score,
                standard.service_cents_per_passenger,
                standard.ancillary_cents_per_passenger
            ),
            (600, 900, 900)
        );
        assert_eq!(
            (
                premium.score,
                premium.service_cents_per_passenger,
                premium.ancillary_cents_per_passenger
            ),
            (750, 2000, 400)
        );
    }
}
