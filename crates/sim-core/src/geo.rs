//! Spherical geometry: great-circle distances and arcs.
//!
//! # Determinism
//! All trigonometry goes through `libm`, never the platform maths library, so
//! results are bit-identical on every platform.

use serde::{Deserialize, Serialize};

/// Mean Earth radius used for all distances, in kilometres.
pub const EARTH_RADIUS_KM: f64 = 6371.0;

/// Highest latitude a Web Mercator map can show, in degrees.
///
/// Map renderers that tile in Web Mercator (MapLibre, also in its globe view)
/// clamp anything beyond this latitude to it, so a line through the polar cap
/// would be drawn as a ring around the cap edge instead of crossing it.
pub const WEB_MERCATOR_MAX_LAT_DEG: f64 = 85.051_128_779_806_59;

/// A point on the globe in decimal degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LatLon {
    /// Latitude in degrees, positive north. Range: -90..=90.
    pub lat_deg: f64,
    /// Longitude in degrees, positive east. Range: -180..=180.
    pub lon_deg: f64,
}

/// Unit vector on the sphere, used for interpolation.
#[derive(Clone, Copy)]
struct Vec3 {
    x: f64,
    y: f64,
    z: f64,
}

impl LatLon {
    fn to_vec3(self) -> Vec3 {
        let lat = self.lat_deg.to_radians();
        let lon = self.lon_deg.to_radians();
        let cos_lat = libm::cos(lat);
        Vec3 {
            x: cos_lat * libm::cos(lon),
            y: cos_lat * libm::sin(lon),
            z: libm::sin(lat),
        }
    }
}

/// Returns the central angle between two points, in radians.
///
/// Uses the haversine formula, which stays accurate for short distances.
fn central_angle(a: LatLon, b: LatLon) -> f64 {
    let dlat = (b.lat_deg - a.lat_deg).to_radians();
    let dlon = (b.lon_deg - a.lon_deg).to_radians();
    let s_lat = libm::sin(dlat / 2.0);
    let s_lon = libm::sin(dlon / 2.0);
    let h = s_lat * s_lat + libm::cos(a.lat_deg.to_radians()) * libm::cos(b.lat_deg.to_radians()) * s_lon * s_lon;
    2.0 * libm::asin(libm::sqrt(h.clamp(0.0, 1.0)))
}

/// Computes the great-circle distance between two points.
///
/// # Returns
/// Distance in kilometres on a sphere of radius [`EARTH_RADIUS_KM`].
///
/// # Examples
/// ```
/// use sim_core::geo::{great_circle_km, LatLon};
/// let equator_a = LatLon { lat_deg: 0.0, lon_deg: 0.0 };
/// let equator_b = LatLon { lat_deg: 0.0, lon_deg: 90.0 };
/// let km = great_circle_km(equator_a, equator_b);
/// assert!((km - 10007.5).abs() < 1.0);
/// ```
pub fn great_circle_km(a: LatLon, b: LatLon) -> f64 {
    central_angle(a, b) * EARTH_RADIUS_KM
}

/// Samples the great-circle arc from `a` to `b` for drawing on a map.
///
/// Longitudes are "unwrapped": each point's longitude is shifted by a
/// multiple of 360° so it is within 180° of the previous point. A route that
/// crosses the antimeridian therefore continues past ±180° instead of jumping
/// across the map, which is what map renderers expect for a single line.
///
/// # Arguments
/// * `a`, `b` - End points.
/// * `step_km` - Target spacing between samples, in kilometres. Must be > 0.
///
/// # Returns
/// At least two points `[lon_deg, lat_deg]`, starting at `a` and ending at `b`,
/// rounded to 1e-4 degrees (about 11 m) to keep payloads small.
///
/// # Determinism
/// Uses `libm` only; no RNG.
pub fn great_circle_arc(a: LatLon, b: LatLon, step_km: f64) -> Vec<[f64; 2]> {
    let omega = central_angle(a, b);
    let distance_km = omega * EARTH_RADIUS_KM;
    let segments = if step_km > 0.0 {
        libm::ceil(distance_km / step_km).clamp(1.0, 4096.0) as usize
    } else {
        1
    };
    let (va, vb) = (a.to_vec3(), b.to_vec3());
    let sin_omega = libm::sin(omega);

    let mut points = Vec::with_capacity(segments + 1);
    let mut prev_lon = a.lon_deg;
    for i in 0..=segments {
        let t = i as f64 / segments as f64;
        let (lat_deg, mut lon_deg) = if sin_omega.abs() < 1e-12 {
            // Coincident points: no well-defined arc, use linear interpolation.
            (
                a.lat_deg + (b.lat_deg - a.lat_deg) * t,
                a.lon_deg + (b.lon_deg - a.lon_deg) * t,
            )
        } else {
            let wa = libm::sin((1.0 - t) * omega) / sin_omega;
            let wb = libm::sin(t * omega) / sin_omega;
            let x = wa * va.x + wb * vb.x;
            let y = wa * va.y + wb * vb.y;
            let z = wa * va.z + wb * vb.z;
            (
                libm::atan2(z, libm::sqrt(x * x + y * y)).to_degrees(),
                libm::atan2(y, x).to_degrees(),
            )
        };
        while lon_deg - prev_lon > 180.0 {
            lon_deg -= 360.0;
        }
        while lon_deg - prev_lon < -180.0 {
            lon_deg += 360.0;
        }
        prev_lon = lon_deg;
        points.push([round_1e4(lon_deg), round_1e4(lat_deg)]);
    }
    points
}

/// A line cut where it crosses the edge of a latitude band.
///
/// See [`split_at_latitude_limit`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LatitudeSplit {
    /// Parts within the band, in input order.
    pub inside: Vec<Vec<[f64; 2]>>,
    /// Parts beyond the band (over a polar cap), in input order.
    pub outside: Vec<Vec<[f64; 2]>>,
}

/// Splits a sampled line where it crosses the latitude band `±max_lat_deg`.
///
/// Every cut point lies exactly on the band edge and ends the part on one side
/// and starts the part on the other, so the parts join without gaps. Maps
/// draw the inside parts as normal lines; the outside parts cross a polar cap
/// that Web Mercator cannot show and need a renderer that works on the sphere.
/// Use [`WEB_MERCATOR_MAX_LAT_DEG`] for maps.
///
/// # Arguments
/// * `points` - Line as `[lon_deg, lat_deg]`, e.g. from [`great_circle_arc`].
/// * `max_lat_deg` - Band limit in degrees, > 0.
///
/// # Returns
/// The parts on each side; every part has at least two points.
///
/// # Determinism
/// Linear interpolation only; no RNG.
pub fn split_at_latitude_limit(points: &[[f64; 2]], max_lat_deg: f64) -> LatitudeSplit {
    let inside = |p: &[f64; 2]| p[1].abs() <= max_lat_deg;
    // Point where segment p-q crosses the band edge.
    let crossing = |p: &[f64; 2], q: &[f64; 2]| {
        let edge = max_lat_deg.copysign(if inside(p) { q[1] } else { p[1] });
        let t = (edge - p[1]) / (q[1] - p[1]);
        [round_1e4(p[0] + (q[0] - p[0]) * t), edge]
    };

    let mut split = LatitudeSplit::default();
    let mut current: Vec<[f64; 2]> = Vec::new();
    for (i, point) in points.iter().enumerate() {
        if let Some(prev) = i.checked_sub(1).map(|j| &points[j])
            && inside(prev) != inside(point)
        {
            let cut = crossing(prev, point);
            current.push(cut);
            let finished = std::mem::replace(&mut current, vec![cut]);
            if inside(prev) {
                split.inside.push(finished);
            } else {
                split.outside.push(finished);
            }
        }
        current.push(*point);
    }
    if points.last().is_some_and(inside) {
        split.inside.push(current);
    } else {
        split.outside.push(current);
    }
    split.inside.retain(|part| part.len() >= 2);
    split.outside.retain(|part| part.len() >= 2);
    split
}

fn round_1e4(value: f64) -> f64 {
    libm::round(value * 1e4) / 1e4
}

#[cfg(test)]
mod tests {
    use super::*;

    const LHR: LatLon = LatLon {
        lat_deg: 51.4706,
        lon_deg: -0.461941,
    };
    const JFK: LatLon = LatLon {
        lat_deg: 40.639801,
        lon_deg: -73.7789,
    };
    const NRT: LatLon = LatLon {
        lat_deg: 35.764702,
        lon_deg: 140.386002,
    };
    const SFO: LatLon = LatLon {
        lat_deg: 37.618999,
        lon_deg: -122.375,
    };

    #[test]
    fn lhr_jfk_distance_is_about_5540_km() {
        let km = great_circle_km(LHR, JFK);
        assert!((km - 5540.0).abs() < 15.0, "{km}");
    }

    #[test]
    fn arc_starts_and_ends_at_endpoints() {
        let arc = great_circle_arc(LHR, JFK, 100.0);
        assert_eq!(arc.first(), Some(&[round_1e4(LHR.lon_deg), round_1e4(LHR.lat_deg)]));
        let last = arc.last().unwrap();
        assert!((last[0] - JFK.lon_deg).abs() < 1e-3 && (last[1] - JFK.lat_deg).abs() < 1e-3);
        assert_eq!(arc.len(), 57);
    }

    #[test]
    fn transpacific_arc_is_unwrapped_across_the_antimeridian() {
        let arc = great_circle_arc(NRT, SFO, 100.0);
        for pair in arc.windows(2) {
            assert!((pair[1][0] - pair[0][0]).abs() < 10.0, "jump between {pair:?}");
        }
        let last = arc.last().unwrap();
        assert!((last[0] - (SFO.lon_deg + 360.0)).abs() < 1e-3);
    }

    #[test]
    fn polar_route_is_split_at_the_mercator_limit() {
        // Seattle to a point beyond the North Pole: the arc passes ~89.6 N.
        let sea = LatLon {
            lat_deg: 47.449,
            lon_deg: -122.309,
        };
        let far = LatLon {
            lat_deg: 40.0,
            lon_deg: 60.0,
        };
        let arc = great_circle_arc(sea, far, 100.0);
        assert!(arc.iter().any(|p| p[1] > WEB_MERCATOR_MAX_LAT_DEG));
        let split = split_at_latitude_limit(&arc, WEB_MERCATOR_MAX_LAT_DEG);
        assert_eq!(split.inside.len(), 2);
        assert_eq!(split.outside.len(), 1);
        for part in &split.inside {
            assert!(part.iter().all(|p| p[1] <= WEB_MERCATOR_MAX_LAT_DEG));
        }
        let polar = &split.outside[0];
        // The polar part starts where the first inside part ends and ends
        // where the second begins, so the three join without gaps.
        assert_eq!(split.inside[0].last(), polar.first());
        assert_eq!(polar.last(), split.inside[1].first());
        assert_eq!(polar.first().map(|p| p[1]), Some(WEB_MERCATOR_MAX_LAT_DEG));
        let total: usize = split.inside.iter().chain(&split.outside).map(|p| p.len()).sum();
        assert_eq!(total, arc.len() + 4);
    }

    #[test]
    fn line_inside_the_band_is_unchanged() {
        let arc = great_circle_arc(LHR, JFK, 100.0);
        let split = split_at_latitude_limit(&arc, WEB_MERCATOR_MAX_LAT_DEG);
        assert_eq!(split.inside, vec![arc]);
        assert!(split.outside.is_empty());
    }

    #[test]
    fn same_point_gives_a_degenerate_arc() {
        let arc = great_circle_arc(LHR, LHR, 100.0);
        assert_eq!(arc.len(), 2);
    }
}
