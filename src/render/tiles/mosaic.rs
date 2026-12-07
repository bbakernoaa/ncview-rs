//! Tile mosaic assembly into the geographic backdrop extent.
//!
//! The extent semantics mirror `map_background::extent` exactly so tile
//! pixels align with the bundled backdrop used for missing-tile holes.

use std::{collections::HashMap, sync::Arc};

use image::RgbImage;
use rayon::prelude::*;

use super::math::{self, TileCoord};
use crate::data::slice::CoordinateGrid;

/// Geographic window of the current view (same rules as the bundled backdrop).
#[derive(Debug, Clone, Copy)]
pub struct Extent {
    pub min_lon: f64,
    pub max_lon: f64,
    pub min_lat: f64,
    pub max_lat: f64,
}

impl Extent {
    pub fn lon_span(self) -> f64 {
        (self.max_lon - self.min_lon).max(f64::EPSILON)
    }
}

/// Extract the display extent from a coordinate grid, falling back to the
/// whole world. Mirrors `map_background::extent` (0–360 detection, ±350°
/// normalization) so both backdrop sources stay pixel-aligned.
pub fn extent(coordinates: Option<&CoordinateGrid>) -> Extent {
    let Some(grid) = coordinates else {
        return Extent {
            min_lon: -180.0,
            max_lon: 180.0,
            min_lat: -90.0,
            max_lat: 90.0,
        };
    };
    let mut min_lon = f64::INFINITY;
    let mut max_lon = f64::NEG_INFINITY;
    let mut min_lat = f64::INFINITY;
    let mut max_lat = f64::NEG_INFINITY;
    if let Some(latitude) = grid.latitude.as_ref() {
        for value in latitude.iter().copied().filter(|value| value.is_finite()) {
            min_lat = min_lat.min(value);
            max_lat = max_lat.max(value);
        }
    } else if let Some(latitude) = grid.latitude_axis.as_ref() {
        for value in latitude.iter().copied().filter(|value| value.is_finite()) {
            min_lat = min_lat.min(value);
            max_lat = max_lat.max(value);
        }
    }
    if let Some(longitude) = grid.longitude.as_ref() {
        for value in longitude.iter().copied().filter(|value| value.is_finite()) {
            min_lon = min_lon.min(value);
            max_lon = max_lon.max(value);
        }
    } else if let Some(longitude) = grid.longitude_axis.as_ref() {
        for value in longitude.iter().copied().filter(|value| value.is_finite()) {
            min_lon = min_lon.min(value);
            max_lon = max_lon.max(value);
        }
    }
    if !min_lon.is_finite()
        || !max_lon.is_finite()
        || !min_lat.is_finite()
        || !max_lat.is_finite()
        || (max_lon - min_lon).abs() < f64::EPSILON
        || (max_lat - min_lat).abs() < f64::EPSILON
    {
        return Extent {
            min_lon: -180.0,
            max_lon: 180.0,
            min_lat: -90.0,
            max_lat: 90.0,
        };
    }
    let zero_to_360 = min_lon >= -1.0e-6 && max_lon > 180.0 + 1.0e-6;
    if (max_lon - min_lon).abs() >= 350.0 {
        if zero_to_360 {
            min_lon = 0.0;
            max_lon = 360.0;
        } else {
            min_lon = -180.0;
            max_lon = 180.0;
        }
    }
    Extent {
        min_lon,
        max_lon,
        min_lat,
        max_lat,
    }
}

/// Overwrite fallback pixels with available tile imagery. Output stays
/// geographic north-up, matching the bundled backdrop orientation. Pixels
/// beyond the Mercator latitude limit keep the fallback (polar caps).
pub fn composite(
    base: &RgbImage,
    tiles: &HashMap<TileCoord, Arc<RgbImage>>,
    extent: Extent,
    zoom: u8,
) -> RgbImage {
    let width = base.width() as usize;
    let height = base.height() as usize;
    let mut output = base.clone();
    if tiles.is_empty() || width == 0 || height == 0 {
        return output;
    }
    let lon_span = extent.lon_span();
    let lat_span = (extent.max_lat - extent.min_lat).max(f64::EPSILON);
    let tile_px = 256.0f64;
    let rows: Vec<(usize, &mut [u8])> = output.as_mut().chunks_mut(width * 3).enumerate().collect();
    rows.into_par_iter().for_each(|(py, row)| {
        let lat = extent.max_lat - (py as f64 + 0.5) / height as f64 * lat_span;
        if lat.abs() > math::latitude_limit() {
            return;
        }
        for (px, chunk) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let lon = extent.min_lon + (px as f64 + 0.5) / width as f64 * lon_span;
            let (xf, yf) = math::lonlat_to_tile(lon, lat, zoom);
            let coord = TileCoord::from_i64(zoom, xf.floor() as i64, yf.floor() as i64);
            let Some(tile) = tiles.get(&coord) else {
                continue;
            };
            // Bilinear minification: tile resolution meets or exceeds the
            // surface (select_zoom ceils), so averaging neighbors keeps
            // coastlines and labels clean instead of nearest-aliasing.
            let u = (xf - xf.floor()) * tile_px - 0.5;
            let v = (yf - yf.floor()) * tile_px - 0.5;
            chunk.copy_from_slice(&sample_bilinear(tile, u, v));
        }
    });
    output
}

/// Bilinear sample at continuous tile-pixel coordinates (pixel centers at
/// integer + 0.5). Neighbors clamp inside the tile; seams stay hard edges.
fn sample_bilinear(tile: &RgbImage, u: f64, v: f64) -> [u8; 3] {
    let max_x = f64::from(tile.width().saturating_sub(1));
    let max_y = f64::from(tile.height().saturating_sub(1));
    let u = u.clamp(0.0, max_x);
    let v = v.clamp(0.0, max_y);
    let x0 = u.floor();
    let y0 = v.floor();
    let x1 = (x0 + 1.0).min(max_x);
    let y1 = (y0 + 1.0).min(max_y);
    let fx = u - x0;
    let fy = v - y0;
    let p00 = tile.get_pixel(x0 as u32, y0 as u32).0;
    let p10 = tile.get_pixel(x1 as u32, y0 as u32).0;
    let p01 = tile.get_pixel(x0 as u32, y1 as u32).0;
    let p11 = tile.get_pixel(x1 as u32, y1 as u32).0;
    let mut out = [0u8; 3];
    for channel in 0..3 {
        let top = f64::from(p00[channel]) * (1.0 - fx) + f64::from(p10[channel]) * fx;
        let bottom = f64::from(p01[channel]) * (1.0 - fx) + f64::from(p11[channel]) * fx;
        out[channel] = (top * (1.0 - fy) + bottom * fy).round() as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_tile_set_returns_base_unchanged() {
        let base = RgbImage::from_pixel(4, 4, image::Rgb([9, 9, 9]));
        let out = composite(
            &base,
            &HashMap::new(),
            Extent {
                min_lon: 0.0,
                max_lon: 10.0,
                min_lat: 0.0,
                max_lat: 10.0,
            },
            3,
        );
        assert_eq!(out.as_raw(), base.as_raw());
    }

    #[test]
    fn polar_band_keeps_fallback_pixels() {
        // 32 rows: the first/last pixel centers sit at ±87.2°, beyond the
        // Mercator limit, and must keep the fallback color.
        let base = RgbImage::from_pixel(4, 32, image::Rgb([9, 9, 9]));
        let mut tiles = HashMap::new();
        for x in 0..2 {
            for y in 0..2 {
                tiles.insert(
                    TileCoord::new(1, x, y),
                    Arc::new(RgbImage::from_pixel(256, 256, image::Rgb([1, 1, 1]))),
                );
            }
        }
        let out = composite(
            &base,
            &tiles,
            Extent {
                min_lon: -180.0,
                max_lon: 180.0,
                min_lat: -90.0,
                max_lat: 90.0,
            },
            1,
        );
        // Top and bottom rows lie beyond ±85.05° and must stay fallback.
        for x in 0..4 {
            assert_eq!(out.get_pixel(x, 0).0, [9, 9, 9]);
            assert_eq!(out.get_pixel(x, 31).0, [9, 9, 9]);
        }
    }
}

#[cfg(test)]
mod seam_tests {
    use super::*;

    #[test]
    fn antimeridian_seam_tiles_land_on_correct_sides() {
        // Extent 170E..190E at zoom 2: west half from x=3, east half x=0.
        let base = RgbImage::from_pixel(8, 4, image::Rgb([9, 9, 9]));
        let mut tiles = HashMap::new();
        tiles.insert(
            TileCoord::new(2, 3, 1),
            Arc::new(RgbImage::from_pixel(256, 256, image::Rgb([200, 0, 0]))),
        );
        tiles.insert(
            TileCoord::new(2, 0, 1),
            Arc::new(RgbImage::from_pixel(256, 256, image::Rgb([0, 0, 200]))),
        );
        let extent = Extent {
            min_lon: 170.0,
            max_lon: 190.0,
            min_lat: -10.0,
            max_lat: 10.0,
        };
        let out = composite(&base, &tiles, extent, 2);
        // Left columns (lon<180) red, right columns (lon>180) blue.
        // Row 1 sits at +2.5° latitude, inside tile row y=1.
        assert_eq!(out.get_pixel(0, 1).0, [200, 0, 0]);
        assert_eq!(out.get_pixel(7, 1).0, [0, 0, 200]);
    }

    #[test]
    fn zero_to_360_extent_maps_without_mirror_gaps() {
        let base = RgbImage::from_pixel(8, 4, image::Rgb([9, 9, 9]));
        let mut tiles = HashMap::new();
        for x in 0..4 {
            tiles.insert(
                TileCoord::new(2, x, 1),
                Arc::new(RgbImage::from_pixel(256, 256, image::Rgb([1, 2, 3]))),
            );
        }
        let extent = Extent {
            min_lon: 0.0,
            max_lon: 360.0,
            min_lat: -10.0,
            max_lat: 10.0,
        };
        let out = composite(&base, &tiles, extent, 2);
        for x in 0..8 {
            assert_eq!(out.get_pixel(x, 1).0, [1, 2, 3]);
        }
    }
}
