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
    /// Identifies a route between two airports.
    RouteId
);
