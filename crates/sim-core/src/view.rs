//! Read-only query results sent to the UI.
//!
//! These types are serialised with serde and mirrored to TypeScript by
//! `ts-rs` (see `ui/src/bindings/`). They carry display data only; the UI must
//! not derive game rules from them.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::game_data::GameData;
use crate::geo::{WEB_MERCATOR_MAX_LAT_DEG, great_circle_arc, split_at_latitude_limit};
use crate::ids::{AirlineId, AirportId, RouteId};
use crate::world::{Route, World};

/// An airport as drawn on the map.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AirportMarker {
    /// Airport ID.
    pub id: AirportId,
    /// IATA code, shown as the label.
    pub iata_code: String,
    /// Display name.
    pub name: String,
    /// Longitude in degrees.
    pub lon_deg: f64,
    /// Latitude in degrees.
    pub lat_deg: f64,
}

/// A route as drawn on the map: a sampled great-circle arc per leg.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RouteArc {
    /// Route ID.
    pub id: RouteId,
    /// Operating airline.
    pub airline: AirlineId,
    /// First airport.
    pub origin: AirportId,
    /// Last airport.
    pub destination: AirportId,
    /// Every airport in outbound order, the first and last included.
    pub stops: Vec<AirportId>,
    /// Length flown one way over every leg, rounded to whole kilometres.
    pub distance_km: u32,
    /// Arc parts within the latitudes a Web Mercator map can show, as
    /// `[lon_deg, lat_deg]` points with longitudes unwrapped across the
    /// antimeridian (see [`crate::geo::great_circle_arc`]). Each leg has one
    /// part, or two if it crosses a pole.
    pub path_parts: Vec<Vec<[f64; 2]>>,
    /// Arc parts over a polar cap, beyond ±85.05° latitude. They join the
    /// ends of `path_parts` exactly; only the globe view can draw them (see
    /// [`crate::geo::split_at_latitude_limit`]). Empty for most routes.
    pub polar_parts: Vec<Vec<[f64; 2]>>,
}

/// Everything the map needs to draw a route network.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RouteNetwork {
    /// Airports served by at least one route, sorted by ID.
    pub airports: Vec<AirportMarker>,
    /// Routes sorted by ID.
    pub routes: Vec<RouteArc>,
}

/// Builds the map geometry of one airline's open routes.
///
/// # Arguments
/// * `world` - The current world state.
/// * `data` - The game data the world was built from.
/// * `airline` - Whose routes to draw.
///
/// # Returns
/// The served airports and one great-circle arc per open route, both sorted
/// by ID. Arc points are spaced by `[map] arc_step_km` in `rules.toml`.
pub fn route_network(world: &World, data: &GameData, airline: AirlineId) -> RouteNetwork {
    network_of(world.open_routes(airline).collect(), data)
}

/// Builds the map geometry of every other airline's open routes, for the
/// map's competitor layer.
///
/// # Arguments
/// * `world` - The current world state.
/// * `data` - The game data the world was built from.
/// * `player` - The airline whose routes are left out.
///
/// # Returns
/// As [`route_network`]; each arc names its airline.
pub fn rival_network(world: &World, data: &GameData, player: AirlineId) -> RouteNetwork {
    let routes = world
        .routes
        .iter()
        .filter(|r| r.is_open && r.airline != player)
        .collect();
    network_of(routes, data)
}

fn network_of(routes: Vec<&Route>, data: &GameData) -> RouteNetwork {
    let served: BTreeSet<AirportId> = routes.iter().flat_map(|r| r.stops.iter().copied()).collect();
    let airports = served
        .iter()
        .map(|&id| {
            let a = data.airport(id);
            AirportMarker {
                id: a.id,
                iata_code: a.iata_code.clone(),
                name: a.name.clone(),
                lon_deg: a.position.lon_deg,
                lat_deg: a.position.lat_deg,
            }
        })
        .collect();
    let arc_step_km = data.rules.map.arc_step_km;
    let routes = routes
        .iter()
        .map(|r| {
            let mut path_parts = Vec::new();
            let mut polar_parts = Vec::new();
            for leg in r.stops.windows(2) {
                let arc = great_circle_arc(
                    data.airport(leg[0]).position,
                    data.airport(leg[1]).position,
                    arc_step_km,
                );
                let split = split_at_latitude_limit(&arc, WEB_MERCATOR_MAX_LAT_DEG);
                path_parts.extend(split.inside);
                polar_parts.extend(split.outside);
            }
            RouteArc {
                id: r.id,
                airline: r.airline,
                origin: r.origin(),
                destination: r.destination(),
                stops: r.stops.clone(),
                distance_km: r.flown_km(),
                path_parts,
                polar_parts,
            }
        })
        .collect();
    RouteNetwork { airports, routes }
}
