//! Web Mercator slippy-map tile math (EPSG:3857).
//!
//! Formulas follow the OSM slippy-map tilenames convention:
//! `n = 2^z`, `x = floor(n·(lon+180)/360)`,
//! `y = floor(n·(1 − asinh(tan(lat))/π)/2)`. Latitude is clamped to the
//! Mercator limit; `x` wraps modulo `n`, `y` clamps and never wraps.

use std::f64::consts::PI;

/// Maximum latitude representable in Web Mercator: `atan(sinh π)` in degrees.
pub const fn latitude_limit() -> f64 {
    85.051_128_779_806_59
}

/// One tile coordinate in the slippy-map grid. Preset identity is tracked by
/// the caller so this type stays a pure geometric key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileCoord {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

impl TileCoord {
    /// Construct with `x` wrapped modulo `2^z` and `y` clamped to `[0, 2^z)`.
    pub fn new(z: u8, x: u32, y: u32) -> Self {
        let n = 1u32 << z.min(30);
        Self {
            z,
            x: x % n,
            y: y.min(n - 1),
        }
    }

    /// Construct from possibly-negative indices (antimeridian west wrap).
    pub fn from_i64(z: u8, x: i64, y: i64) -> Self {
        let n = i64::from(1u32 << z.min(30));
        Self {
            z,
            x: x.rem_euclid(n) as u32,
            y: y.clamp(0, n - 1) as u32,
        }
    }
}

/// Forward projection: fractional tile indices for a lon/lat at zoom `z`.
/// Latitude is clamped to ±[`latitude_limit`]; longitude is not wrapped here
/// so callers can keep continuous sequences across the antimeridian.
pub fn lonlat_to_tile(lon: f64, lat: f64, z: u8) -> (f64, f64) {
    let n = f64::from(1u32 << z.min(30));
    let lat = lat.clamp(-latitude_limit(), latitude_limit());
    let x = n * (lon + 180.0) / 360.0;
    let y = n * (1.0 - lat.to_radians().tan().asinh() / PI) / 2.0;
    // Round-off at the exact Mercator edge can push y a hair past [0, n);
    // keep fractional indices inside the grid so floor() selects edge tiles.
    (x, y.clamp(0.0, n - 1e-9))
}

/// Inverse projection: lon/lat of a tile's north-west corner.
pub fn tile_nw_corner(z: u8, x: u32, y: u32) -> (f64, f64) {
    let n = f64::from(1u32 << z.min(30));
    let lon = f64::from(x) / n * 360.0 - 180.0;
    let lat = (PI * (1.0 - 2.0 * f64::from(y) / n))
        .sinh()
        .atan()
        .to_degrees();
    (lon, lat)
}

/// Choose the zoom whose tile ground resolution meets or exceeds the output
/// surface: `z = ceil(log2(surface_width_px · 360 / (lon_span · 256)))`,
/// clamped to the provider range. Never under-resolve the surface — tiles
/// are minified (clean) rather than nearest-upscaled (blocky). A degenerate
/// (zero) span selects the finest zoom, a non-finite span the coarsest.
pub fn select_zoom(lon_span: f64, surface_width_px: usize, min_zoom: u8, max_zoom: u8) -> u8 {
    if !lon_span.is_finite() || surface_width_px == 0 {
        return min_zoom;
    }
    if lon_span <= f64::EPSILON {
        return max_zoom;
    }
    let ideal = (surface_width_px as f64 * 360.0 / (lon_span * 256.0)).log2();
    if !ideal.is_finite() {
        return min_zoom;
    }
    (ideal.ceil() as i32).clamp(i32::from(min_zoom), i32::from(max_zoom)) as u8
}

/// Tile set covering a geographic extent at zoom `z`. Longitudes may exceed
/// ±180 (0–360 convention or antimeridian-crossing windows); `x` wraps modulo
/// `2^z` and duplicates are removed. Latitude beyond the Mercator limit is
/// clamped, so polar caps are simply not requested.
pub fn visible_tiles(
    min_lon: f64,
    max_lon: f64,
    min_lat: f64,
    max_lat: f64,
    z: u8,
) -> Vec<TileCoord> {
    if !min_lon.is_finite() || !max_lon.is_finite() || !min_lat.is_finite() || !max_lat.is_finite()
    {
        return Vec::new();
    }
    let n = 1u32 << z.min(30);
    let (x0, y_top) = lonlat_to_tile(min_lon, max_lat, z);
    let (x1, y_bottom) = lonlat_to_tile(max_lon, min_lat, z);
    let x_start = x0.floor() as i64;
    // A full-world window lands exactly on n; keep the last column inclusive
    // only when the extent genuinely stops inside a tile.
    let x_end = if (x1 - x1.floor()).abs() < 1e-9 && x1 > x0 {
        x1 as i64 - 1
    } else {
        x1.floor() as i64
    };
    let y_start = (y_top.floor() as i64).clamp(0, i64::from(n) - 1);
    let y_end = (y_bottom.floor() as i64).clamp(0, i64::from(n) - 1);
    let mut tiles = Vec::new();
    let columns = (x_end - x_start + 1).min(i64::from(n));
    for dx in 0..columns {
        let x = (x_start + dx).rem_euclid(i64::from(n)) as u32;
        for y in y_start..=y_end {
            tiles.push(TileCoord { z, x, y: y as u32 });
        }
    }
    tiles.sort_unstable();
    tiles.dedup();
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_point_extent_selects_finite_tile_set() {
        let tiles = visible_tiles(10.0, 10.0, 45.0, 45.0, 5);
        assert_eq!(tiles.len(), 1);
    }

    #[test]
    fn non_finite_extent_is_empty_not_panic() {
        assert!(visible_tiles(f64::NAN, 10.0, 0.0, 10.0, 3).is_empty());
    }
}
