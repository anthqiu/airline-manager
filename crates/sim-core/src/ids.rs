//! Strongly-typed entity IDs.
//!
//! Every entity is referenced by a newtype integer ID, never by a raw integer
//! or by an index into an unrelated collection. IDs are dense and start at 0,
//! so they double as indices into the `Vec` that owns the entities.

use serde::{Deserialize, Serialize};

macro_rules! entity_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
        #[serde(transparent)]
        pub struct $name(pub u32);

        impl $name {
            /// Returns the ID as a `usize` index into the owning collection.
            pub fn index(self) -> usize {
                self.0 as usize
            }
        }
    };
}

entity_id!(
    /// Identifies an [`Airport`](crate::airport::Airport).
    AirportId
);
entity_id!(
    /// Identifies a route between two airports (an M0 demo route or a [`Route`](crate::world::Route)).
    RouteId
);
entity_id!(
    /// Identifies a [`City`](crate::city::City).
    CityId
);
entity_id!(
    /// Identifies an [`AircraftType`](crate::aircraft_type::AircraftType).
    AircraftTypeId
);
entity_id!(
    /// Identifies an individual [`Aircraft`](crate::world::Aircraft).
    AircraftId
);
entity_id!(
    /// Identifies an [`Airline`](crate::world::Airline).
    AirlineId
);
entity_id!(
    /// Identifies an economic region (`[[economy.regions]]` in `rules.toml`).
    RegionId
);
entity_id!(
    /// Identifies a directional city-pair [`Market`](crate::demand::Market).
    MarketId
);

/// Identifies a service preset of one airline
/// ([`ServicePresetDef`](crate::service::ServicePresetDef)).
///
/// IDs 0 to 2 are the built-in presets every airline has
/// ([`ServicePresetId::LOW_COST`], [`ServicePresetId::STANDARD`],
/// [`ServicePresetId::PREMIUM`]); an airline's own presets start at
/// [`ServicePresetId::FIRST_CUSTOM`]. IDs are per airline: the same ID can
/// name different presets at two airlines.
///
/// Serialises as a number. For saves and data files written before presets
/// had IDs it also reads the old names `"low_cost"`, `"standard"` and `"premium"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(transparent)]
pub struct ServicePresetId(pub u16);

impl ServicePresetId {
    /// No frills, paid extras.
    pub const LOW_COST: ServicePresetId = ServicePresetId(0);
    /// The usual full-service economy product.
    pub const STANDARD: ServicePresetId = ServicePresetId(1);
    /// Generous service, few extras sold.
    pub const PREMIUM: ServicePresetId = ServicePresetId(2);
    /// The first ID of an airline's own presets.
    pub const FIRST_CUSTOM: ServicePresetId = ServicePresetId(3);

    /// Whether this is one of the three built-in presets.
    pub fn is_builtin(self) -> bool {
        self < Self::FIRST_CUSTOM
    }

    /// Key of a built-in preset (`low_cost`, `standard`, `premium`), as in
    /// `[service.presets]` of `rules.toml` and the UI's translations.
    pub fn builtin_key(self) -> Option<&'static str> {
        match self {
            Self::LOW_COST => Some("low_cost"),
            Self::STANDARD => Some("standard"),
            Self::PREMIUM => Some("premium"),
            _ => None,
        }
    }
}

impl Default for ServicePresetId {
    fn default() -> Self {
        Self::STANDARD
    }
}

impl<'de> Deserialize<'de> for ServicePresetId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        /// A number, or a built-in preset's old name.
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Id(u16),
            Name(String),
        }
        match Raw::deserialize(deserializer)? {
            Raw::Id(id) => Ok(ServicePresetId(id)),
            Raw::Name(name) => [Self::LOW_COST, Self::STANDARD, Self::PREMIUM]
                .into_iter()
                .find(|p| p.builtin_key() == Some(name.as_str()))
                .ok_or_else(|| serde::de::Error::custom(format!("unknown service preset `{name}`"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_preset_id_reads_numbers_and_old_names() {
        let ids: Vec<ServicePresetId> = serde_json::from_str(r#"[0, "premium", 7, "low_cost"]"#).unwrap();
        assert_eq!(
            ids,
            [
                ServicePresetId(0),
                ServicePresetId::PREMIUM,
                ServicePresetId(7),
                ServicePresetId::LOW_COST
            ]
        );
        assert_eq!(serde_json::to_string(&ServicePresetId::STANDARD).unwrap(), "1");
        assert!(serde_json::from_str::<ServicePresetId>(r#""gold""#).is_err());
    }
}
