//! Web Mercator tile math contract (contracts/tile-presets.md, research R4).

use ncview_rs::render::tiles::math::{
    TileCoord, latitude_limit, lonlat_to_tile, select_zoom, tile_nw_corner, visible_tiles,
};

fn coord(z: u8, x: u32, y: u32) -> TileCoord {
    TileCoord::new(z, x, y)
}

#[test]
fn forward_projection_matches_slippy_map_formulas() {
    // n = 2^z; x = floor(n*(lon+180)/360); y = floor(n*(1-asinh(tan(lat))/pi)/2)
    let (x, y) = lonlat_to_tile(0.0, 0.0, 1);
    assert_eq!((x.floor(), y.floor()), (1.0, 1.0));
    let (x, y) = lonlat_to_tile(-180.0, 85.0511287798, 2);
    assert_eq!((x.floor(), y.floor()), (0.0, 0.0));
    let (x, y) = lonlat_to_tile(179.9, -85.0511287798, 2);
    assert_eq!((x.floor(), y.floor()), (3.0, 3.0));
}

#[test]
fn inverse_projection_returns_north_west_corner() {
    let (lon, lat) = tile_nw_corner(1, 1, 1);
    assert!((lon - 0.0).abs() < 1e-9);
    assert!((lat - 0.0).abs() < 1e-9);
    let (lon, lat) = tile_nw_corner(0, 0, 0);
    assert!((lon - -180.0).abs() < 1e-9);
    assert!((lat - latitude_limit()).abs() < 1e-6);
}

#[test]
fn latitude_clamps_to_mercator_limit() {
    assert!((latitude_limit() - 85.0511287798).abs() < 1e-6);
    let (_, y_pole) = lonlat_to_tile(0.0, 90.0, 3);
    let (_, y_limit) = lonlat_to_tile(0.0, latitude_limit(), 3);
    assert_eq!(y_pole.floor(), y_limit.floor());
    let (_, y_south) = lonlat_to_tile(0.0, -90.0, 3);
    assert_eq!(y_south.floor(), 7.0);
}

#[test]
fn tile_coord_wraps_x_and_clamps_y() {
    let n = 1u32 << 4;
    assert_eq!(coord(4, n, 0).x, 0);
    assert_eq!(coord(4, n + 3, 0).x, 3);
    // Negative x (antimeridian west wrap) wraps modulo 2^z.
    assert_eq!(TileCoord::from_i64(4, -1, 0).x, n - 1);
    assert_eq!(coord(4, 0, n).y, n - 1);
    assert_eq!(TileCoord::from_i64(4, 0, -5).y, 0);
}

#[test]
fn round_trip_lonlat_tile_corner_is_consistent() {
    for z in [0u8, 3, 7, 12] {
        for &(lon, lat) in &[(-122.4, 37.8), (151.2, -33.9), (0.0, 51.5), (179.99, 0.0)] {
            let (xf, yf) = lonlat_to_tile(lon, lat, z);
            let (corner_lon, corner_lat) = tile_nw_corner(z, xf as u32, yf as u32);
            assert!(corner_lon <= lon + 1e-9, "z={z} lon={lon}");
            assert!(corner_lat >= lat - 1e-9, "z={z} lat={lat}");
        }
    }
}

#[test]
fn zoom_selection_tracks_surface_resolution() {
    // z ≈ log2(surface_width_px * 360 / (extent_lon_span * 256)), clamped.
    // Whole world on a 1024px surface: log2(1024*360/(360*256)) = 2.
    assert_eq!(select_zoom(360.0, 1024, 0, 19), 2);
    // 10 degrees on 1024px: log2(1024*360/(10*256)) ≈ 7.17 -> ceil 8 so tile
    // resolution never falls below the surface.
    assert_eq!(select_zoom(10.0, 1024, 0, 19), 8);
    // Clamp to provider range.
    assert_eq!(select_zoom(360.0, 64, 0, 19), 0);
    assert_eq!(select_zoom(0.001, 4096, 0, 14), 14);
    // Degenerate spans never panic and stay in range.
    assert_eq!(select_zoom(0.0, 1024, 2, 10), 10);
    assert_eq!(select_zoom(f64::NAN, 1024, 0, 19), 0);
}

#[test]
fn visible_tiles_cover_extent_and_wrap_antimeridian() {
    // Extent crossing the antimeridian: 170E..190E (=170W) at zoom 2.
    let tiles = visible_tiles(170.0, 190.0, -10.0, 10.0, 2);
    assert!(!tiles.is_empty());
    let n = 1u32 << 2;
    assert!(tiles.iter().all(|t| t.x < n && t.y < n));
    // Must include tiles on both sides of the seam (x=3 and x=0 at z2).
    assert!(tiles.iter().any(|t| t.x == n - 1));
    assert!(tiles.iter().any(|t| t.x == 0));
    // No duplicates.
    let mut sorted = tiles.clone();
    sorted.sort_by_key(|t| (t.z, t.x, t.y));
    sorted.dedup();
    assert_eq!(sorted.len(), tiles.len());
}

#[test]
fn visible_tiles_zero_to_360_convention_matches_wrapped_extent() {
    // 0..360 global extent at zoom 1 covers all four tiles exactly once.
    let tiles = visible_tiles(0.0, 360.0, -85.0, 85.0, 1);
    assert_eq!(tiles.len(), 4);
}

#[test]
fn visible_tiles_clamp_polar_band() {
    let tiles = visible_tiles(-180.0, 180.0, -90.0, 90.0, 1);
    assert_eq!(tiles.len(), 4);
    assert!(tiles.iter().all(|t| t.y < 2));
}
