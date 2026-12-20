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

/// Splits a sampled line where it leaves the latitude band `±max_lat_deg`.
///
/// Parts beyond the band are dropped, and each part inside it ends exactly on
/// the band edge, so a route over the pole is drawn up to the polar cap and
/// resumes on the far side. Use [`WEB_MERCATOR_MAX_LAT_DEG`] for maps.
///
/// # Arguments
/// * `points` - Line as `[lon_deg, lat_deg]`, e.g. from [`great_circle_arc`].
/// * `max_lat_deg` - Band limit in degrees, > 0.
///
/// # Returns
/// Zero or more parts, each with at least two points, in input order.
///
/// # Determinism
/// Linear interpolation only; no RNG.
pub fn split_at_latitude_limit(points: &[[f64; 2]], max_lat_deg: f64) -> Vec<Vec<[f64; 2]>> {
    let inside = |p: &[f64; 2]| p[1].abs() <= max_lat_deg;
    // Point where segment p-q crosses the band edge on q's side.
    let crossing = |p: &[f64; 2], q: &[f64; 2]| {
        let edge = max_lat_deg.copysign(if inside(q) { p[1] } else { q[1] });
        let t = (edge - p[1]) / (q[1] - p[1]);
        [round_1e4(p[0] + (q[0] - p[0]) * t), edge]
    };

    let mut parts: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut current: Vec<[f64; 2]> = Vec::new();
    for (i, point) in points.iter().enumerate() {
        let prev = i.checked_sub(1).map(|j| &points[j]);
        match (prev, inside(point)) {
            (None, true) => current.push(*point),
            (None, false) => {}
            (Some(prev), true) => {
                if !inside(prev) {
                    current.push(crossing(prev, point));
                }
                current.push(*point);
            }
            (Some(prev), false) => {
                if inside(prev) {
                    current.push(crossing(prev, point));
                    parts.push(std::mem::take(&mut current));
                }
            }
        }
    }
    parts.push(current);
    parts.retain(|part| part.len() >= 2);
    parts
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
        let parts = split_at_latitude_limit(&arc, WEB_MERCATOR_MAX_LAT_DEG);
        assert_eq!(parts.len(), 2);
        for part in &parts {
            assert!(part.iter().all(|p| p[1] <= WEB_MERCATOR_MAX_LAT_DEG));
        }
        assert_eq!(parts[0].last().map(|p| p[1]), Some(WEB_MERCATOR_MAX_LAT_DEG));
        assert_eq!(parts[1].first().map(|p| p[1]), Some(WEB_MERCATOR_MAX_LAT_DEG));
    }

    #[test]
    fn line_inside_the_band_is_unchanged() {
        let arc = great_circle_arc(LHR, JFK, 100.0);
        assert_eq!(split_at_latitude_limit(&arc, WEB_MERCATOR_MAX_LAT_DEG), vec![arc]);
    }

    #[test]
    fn same_point_gives_a_degenerate_arc() {
        let arc = great_circle_arc(LHR, LHR, 100.0);
        assert_eq!(arc.len(), 2);
    }
}
