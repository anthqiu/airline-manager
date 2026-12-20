//! M0 technical prototype: a seeded demo network and a placeholder turn.
//!
//! The milestone M0 checks two technical risks before real gameplay code is
//! written (see the program design doc, "Milestones"):
//!
//! 1. The map can draw an offline basemap and about 1000 routes smoothly.
//!    [`PrototypeWorld::generate`] builds a random but reproducible network
//!    and [`PrototypeWorld::route_network`] turns it into map geometry.
//! 2. The simulation is bit-identical on every platform.
//!    [`PrototypeWorld::advance_month`] is a stand-in for the 10-stage turn
//!    pipeline that exercises the same risky operations (seeded RNG streams,
//!    `libm` transcendental functions, float-to-integer rounding, integer money)
//!    and [`PrototypeWorld::state_hash`] fingerprints the state after each turn.
//!
//! None of the numbers here are gameplay rules. They come from
//! `data/prototype.toml` and this module will be removed once M1 lands the real
//! turn pipeline.

use std::collections::BTreeSet;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::airport::Airport;
use crate::error::DataError;
use crate::geo::{WEB_MERCATOR_MAX_LAT_DEG, great_circle_arc, great_circle_km, split_at_latitude_limit};
use crate::ids::{AirportId, RouteId};
use crate::rng::{Stage, below, stage_rng, standard_normal};
use crate::view::{AirportMarker, RouteArc, RouteNetwork};

const FILE: &str = "prototype.toml";

/// Settings of the M0 prototype, read from `data/prototype.toml`.
///
/// See the comments in that file for units and valid ranges.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrototypeConfig {
    /// Master seed of the demo world.
    pub seed: u64,
    /// Number of demo routes to generate.
    pub route_count: u32,
    /// Shortest allowed route, in kilometres.
    pub min_distance_km: f64,
    /// Longest allowed route, in kilometres.
    pub max_distance_km: f64,
    /// Spacing of points along drawn arcs, in kilometres.
    pub arc_step_km: f64,
    /// Lower bound of a route's base monthly demand, in passengers.
    pub base_demand_min: u32,
    /// Upper bound of a route's base monthly demand, in passengers.
    pub base_demand_max: u32,
    /// Seasonal amplitude as a fraction of base demand.
    pub seasonal_amplitude: f64,
    /// Standard deviation of the log-normal demand noise.
    pub demand_noise_sigma: f64,
    /// Fare in cents per kilometre.
    pub fare_cents_per_km: i64,
    /// Cost in cents per seat-kilometre.
    pub cost_cents_per_km: i64,
}

impl PrototypeConfig {
    /// Parses and validates the contents of `prototype.toml`.
    ///
    /// # Errors
    /// [`DataError::Toml`] for syntax or type errors and
    /// [`DataError::OutOfRange`] for values outside their documented range.
    pub fn from_toml(text: &str) -> Result<Self, DataError> {
        let config: Self = toml::from_str(text).map_err(|source| DataError::Toml { file: FILE, source })?;
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), DataError> {
        let check = |ok: bool, field: &str, reason: &str| {
            if ok {
                Ok(())
            } else {
                Err(DataError::OutOfRange {
                    file: FILE,
                    field: field.into(),
                    reason: reason.into(),
                })
            }
        };
        check(
            (1..=50_000).contains(&self.route_count),
            "route_count",
            "must be 1..=50000",
        )?;
        check(
            self.min_distance_km >= 0.0 && self.min_distance_km < self.max_distance_km,
            "min_distance_km",
            "must be >= 0 and < max_distance_km",
        )?;
        check(self.max_distance_km <= 20_038.0, "max_distance_km", "must be <= 20038")?;
        check(
            (10.0..=1000.0).contains(&self.arc_step_km),
            "arc_step_km",
            "must be 10..=1000",
        )?;
        check(
            self.base_demand_min <= self.base_demand_max && self.base_demand_max <= 1_000_000,
            "base_demand_max",
            "must be >= base_demand_min and <= 1000000",
        )?;
        check(
            (0.0..1.0).contains(&self.seasonal_amplitude),
            "seasonal_amplitude",
            "must be 0.0..1.0",
        )?;
        check(
            (0.0..=1.0).contains(&self.demand_noise_sigma),
            "demand_noise_sigma",
            "must be 0.0..=1.0",
        )?;
        check(
            (1..=100).contains(&self.fare_cents_per_km),
            "fare_cents_per_km",
            "must be 1..=100",
        )?;
        check(
            (1..=100).contains(&self.cost_cents_per_km),
            "cost_cents_per_km",
            "must be 1..=100",
        )?;
        Ok(())
    }
}

/// A route of the demo network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemoRoute {
    /// Route ID; equals the route's index in [`PrototypeWorld::routes`].
    pub id: RouteId,
    /// Origin airport (the lower airport ID of the pair).
    pub origin: AirportId,
    /// Destination airport (the higher airport ID of the pair).
    pub destination: AirportId,
    /// Great-circle distance, rounded to whole kilometres.
    pub distance_km: u32,
    /// Mean monthly passengers before seasonality and noise.
    pub base_demand: u32,
    /// Month (1-12) in which seasonal demand peaks.
    pub peak_month: u8,
}

/// Totals of one simulated month.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonthSummary {
    /// In-game year of the month that was simulated.
    pub year: u32,
    /// In-game month (1-12) that was simulated.
    pub month: u8,
    /// Passengers carried on all routes.
    pub passengers: u64,
    /// Revenue minus cost, in cents.
    pub profit_cents: i64,
}

/// A SHA-256 fingerprint of the simulation state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateHash(pub [u8; 32]);

impl StateHash {
    /// Formats the hash as 64 lowercase hexadecimal digits.
    pub fn to_hex(&self) -> String {
        use std::fmt::Write;
        self.0.iter().fold(String::with_capacity(64), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
    }
}

/// The whole state of the M0 prototype simulation.
#[derive(Debug, Clone, PartialEq)]
pub struct PrototypeWorld {
    /// Master seed that every random stream derives from.
    pub seed: u64,
    /// Year of the next month to simulate (starts at 1).
    pub year: u32,
    /// Month (1-12) of the next month to simulate.
    pub month: u8,
    /// Cash balance of the single demo airline, in cents.
    pub cash_cents: i64,
    /// Routes sorted by ID.
    pub routes: Vec<DemoRoute>,
    /// Passengers carried last month, indexed by [`RouteId`].
    pub last_passengers: Vec<u32>,
}

impl PrototypeWorld {
    /// Generates the demo network: `route_count` distinct airport pairs whose
    /// great-circle distance is within the configured limits.
    ///
    /// # Errors
    /// [`DataError::NotEnoughRoutes`] if too few airport pairs fit the limits.
    ///
    /// # Determinism
    /// Draws from the [`Stage::WorldSetup`] stream only.
    pub fn generate(config: &PrototypeConfig, airports: &[Airport]) -> Result<Self, DataError> {
        let requested = config.route_count as usize;
        let mut rng = stage_rng(config.seed, 0, 0, Stage::WorldSetup);
        let mut pairs: BTreeSet<(AirportId, AirportId)> = BTreeSet::new();
        let mut routes = Vec::with_capacity(requested);
        let airport_count = airports.len() as u64;
        let max_attempts = requested.saturating_mul(200);
        let demand_span = u64::from(config.base_demand_max - config.base_demand_min) + 1;

        let mut attempts = 0;
        while routes.len() < requested && attempts < max_attempts && airport_count >= 2 {
            attempts += 1;
            let a = below(&mut rng, airport_count) as usize;
            let b = below(&mut rng, airport_count) as usize;
            if a == b {
                continue;
            }
            let (lo, hi) = (a.min(b), a.max(b));
            let (origin, destination) = (airports[lo].id, airports[hi].id);
            if pairs.contains(&(origin, destination)) {
                continue;
            }
            let distance_km = great_circle_km(airports[lo].position, airports[hi].position);
            if distance_km < config.min_distance_km || distance_km > config.max_distance_km {
                continue;
            }
            pairs.insert((origin, destination));
            routes.push(DemoRoute {
                id: RouteId(0),
                origin,
                destination,
                distance_km: libm::round(distance_km) as u32,
                base_demand: config.base_demand_min + below(&mut rng, demand_span) as u32,
                peak_month: 1 + below(&mut rng, 12) as u8,
            });
        }
        if routes.len() < requested {
            return Err(DataError::NotEnoughRoutes {
                placed: routes.len(),
                requested,
            });
        }

        routes.sort_by_key(|r| (r.origin, r.destination));
        for (index, route) in routes.iter_mut().enumerate() {
            route.id = RouteId(index as u32);
        }
        Ok(Self {
            seed: config.seed,
            year: 1,
            month: 1,
            cash_cents: 0,
            last_passengers: vec![0; routes.len()],
            routes,
        })
    }

    /// Simulates one month and moves the calendar forward.
    ///
    /// For each route: passengers = base demand × seasonal factor × log-normal
    /// noise, rounded to a whole number; profit = passengers × distance × fare
    /// − base demand × distance × cost.
    ///
    /// # Returns
    /// Totals of the month that was simulated.
    ///
    /// # Determinism
    /// Draws from the [`Stage::Demand`] stream of the simulated month; routes
    /// are processed in ID order; money is summed as `i64` cents.
    pub fn advance_month(&mut self, config: &PrototypeConfig) -> MonthSummary {
        let mut rng = stage_rng(self.seed, self.year, self.month, Stage::Demand);
        let sigma = config.demand_noise_sigma;
        let mut passengers_total: u64 = 0;
        let mut profit_cents: i64 = 0;

        for route in &self.routes {
            let phase = f64::from(i32::from(self.month) - i32::from(route.peak_month)) / 12.0;
            let seasonal = 1.0 + config.seasonal_amplitude * libm::cos(2.0 * core::f64::consts::PI * phase);
            // Mean-one log-normal noise.
            let noise = libm::exp(sigma * standard_normal(&mut rng) - 0.5 * sigma * sigma);
            let passengers =
                libm::round(f64::from(route.base_demand) * seasonal * noise).clamp(0.0, f64::from(u32::MAX)) as u32;

            let distance = i64::from(route.distance_km);
            let revenue = i64::from(passengers) * distance * config.fare_cents_per_km;
            let cost = i64::from(route.base_demand) * distance * config.cost_cents_per_km;
            profit_cents = profit_cents.saturating_add(revenue - cost);
            passengers_total += u64::from(passengers);
            self.last_passengers[route.id.index()] = passengers;
        }

        let summary = MonthSummary {
            year: self.year,
            month: self.month,
            passengers: passengers_total,
            profit_cents,
        };
        self.cash_cents = self.cash_cents.saturating_add(profit_cents);
        if self.month == 12 {
            self.month = 1;
            self.year += 1;
        } else {
            self.month += 1;
        }
        summary
    }

    /// Fingerprints the whole state.
    ///
    /// Every field is fed to SHA-256 in a fixed order as little-endian bytes,
    /// so the hash does not depend on platform, struct layout or serde format.
    pub fn state_hash(&self) -> StateHash {
        let mut h = Sha256::new();
        h.update(b"airline-manager/prototype-world/v1");
        h.update(self.seed.to_le_bytes());
        h.update(self.year.to_le_bytes());
        h.update([self.month]);
        h.update(self.cash_cents.to_le_bytes());
        h.update((self.routes.len() as u64).to_le_bytes());
        for route in &self.routes {
            h.update(route.id.0.to_le_bytes());
            h.update(route.origin.0.to_le_bytes());
            h.update(route.destination.0.to_le_bytes());
            h.update(route.distance_km.to_le_bytes());
            h.update(route.base_demand.to_le_bytes());
            h.update([route.peak_month]);
            h.update(self.last_passengers[route.id.index()].to_le_bytes());
        }
        StateHash(h.finalize().into())
    }

    /// Builds the map geometry of the network.
    ///
    /// # Arguments
    /// * `airports` - The same airport list the world was generated from.
    /// * `arc_step_km` - Spacing of arc samples, in kilometres.
    pub fn route_network(&self, airports: &[Airport], arc_step_km: f64) -> RouteNetwork {
        let served: BTreeSet<AirportId> = self.routes.iter().flat_map(|r| [r.origin, r.destination]).collect();
        let airport_markers = served
            .iter()
            .map(|id| {
                let a = &airports[id.index()];
                AirportMarker {
                    id: a.id,
                    iata_code: a.iata_code.clone(),
                    name: a.name.clone(),
                    lon_deg: a.position.lon_deg,
                    lat_deg: a.position.lat_deg,
                }
            })
            .collect();
        let routes = self
            .routes
            .iter()
            .map(|r| {
                let arc = great_circle_arc(
                    airports[r.origin.index()].position,
                    airports[r.destination.index()].position,
                    arc_step_km,
                );
                let split = split_at_latitude_limit(&arc, WEB_MERCATOR_MAX_LAT_DEG);
                RouteArc {
                    id: r.id,
                    origin: r.origin,
                    destination: r.destination,
                    distance_km: r.distance_km,
                    path_parts: split.inside,
                    polar_parts: split.outside,
                }
            })
            .collect();
        RouteNetwork {
            airports: airport_markers,
            routes,
        }
    }
}

/// Runs the prototype for `turns` months and returns the state hash after each.
///
/// This is the determinism check: two platforms agree if and only if every
/// returned hash matches.
///
/// # Errors
/// Propagates [`PrototypeWorld::generate`] errors.
pub fn run_hash_sequence(
    config: &PrototypeConfig,
    airports: &[Airport],
    turns: u32,
) -> Result<Vec<(MonthSummary, StateHash)>, DataError> {
    let mut world = PrototypeWorld::generate(config, airports)?;
    Ok((0..turns)
        .map(|_| {
            let summary = world.advance_month(config);
            (summary, world.state_hash())
        })
        .collect())
}
