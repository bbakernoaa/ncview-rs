//! Tile backdrop compositing contract: fidelity, default-off, fallback.
//! Offline and deterministic: a mock transport replaces all network I/O.

use std::sync::{Arc, Mutex, MutexGuard};

use ncview_rs::data::slice::{CoordinateGrid, Slice2D, Validity};
use ncview_rs::render::colors::{Palette, ScaleMode};
use ncview_rs::render::raster::rgb_raster_with_options;
use ncview_rs::render::tiles::{self, TileTransport};
use ndarray::Array2;

static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Solid-color PNG tile source; counts requests per URL.
struct MockTransport {
    rgb: [u8; 3],
    fail: bool,
    calls: Mutex<Vec<String>>,
}

impl MockTransport {
    fn new(rgb: [u8; 3], fail: bool) -> Arc<Self> {
        Arc::new(Self {
            rgb,
            fail,
            calls: Mutex::new(Vec::new()),
        })
    }
    fn call_count(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

impl TileTransport for MockTransport {
    fn fetch(&self, url: &str, _user_agent: &str) -> Result<Vec<u8>, String> {
        self.calls.lock().unwrap().push(url.to_owned());
        if self.fail {
            return Err("connection refused".to_owned());
        }
        let image = image::RgbImage::from_pixel(256, 256, image::Rgb(self.rgb));
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgb8(image)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .map_err(|error| error.to_string())?;
        Ok(bytes)
    }
}

fn memory_only_config() -> tiles::TileConfig {
    tiles::TileConfig::from_lookup(|name| (name == "NCVIEW_TILE_CACHE_MB").then(|| "0".to_owned()))
}

fn sample_slice() -> Slice2D {
    let rows = 8;
    let cols = 8;
    let values = Array2::from_shape_fn((rows, cols), |(r, c)| (r * cols + c) as f64);
    let validity = Array2::from_elem((rows, cols), Validity::Finite);
    Slice2D {
        values,
        validity,
        source_bounds: ncview_rs::data::slice::Bounds::new(0, rows, 0, cols).unwrap(),
        statistics: None,
        coordinates: Some(Arc::new(CoordinateGrid {
            latitude: None,
            longitude: None,
            latitude_axis: Some((0..rows).map(|r| 40.0 + r as f64).collect()),
            longitude_axis: Some((0..cols).map(|c| -10.0 + c as f64).collect()),
        })),
        is_diff: false,
        flip_vertical: false,
    }
}

fn render(slice: &Slice2D, land: bool) -> image::RgbImage {
    rgb_raster_with_options(
        slice,
        Palette::Viridis,
        Some((0.0, 63.0)),
        None,
        land,
        ScaleMode::Linear,
        None,
        None,
    )
}

fn wait_for_tiles(timeout_ms: u64) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms);
    while std::time::Instant::now() < deadline {
        if tiles::poll() && tiles::pending_count() == 0 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn default_off_makes_zero_requests() {
    let _guard = serial();
    tiles::reset_for_test();
    tiles::install_config_for_test(memory_only_config());
    let mock = MockTransport::new([200, 30, 30], false);
    tiles::install_transport_for_test(mock.clone());
    let slice = sample_slice();
    let _ = render(&slice, false);
    let _ = render(&slice, true);
    tiles::poll();
    assert_eq!(mock.call_count(), 0);
    tiles::reset_for_test();
}

#[test]
fn enabled_tiles_composite_beneath_data_without_touching_values() {
    let _guard = serial();
    tiles::reset_for_test();
    tiles::install_config_for_test(memory_only_config());
    let mock = MockTransport::new([200, 30, 30], false);
    tiles::install_transport_for_test(mock.clone());
    let slice = sample_slice();
    let values_before = slice.values.clone();
    let validity_before = slice.validity.clone();

    tiles::set_active(Some(tiles::preset::PresetId::Osm));
    let _ = render(&slice, false);
    wait_for_tiles(5_000);
    let with_tiles = render(&slice, false);

    assert!(mock.call_count() > 0, "expected tile fetches");
    assert_eq!(slice.values, values_before, "data values must not change");
    assert_eq!(slice.validity, validity_before, "mask must not change");

    // Data stays dominant: blended pixels are neither pure tile red nor the
    // no-backdrop data color, and the tile hue survives the 0.82 blend.
    let plain = {
        tiles::set_active(None);
        render(&slice, false)
    };
    let mut differs_from_plain = 0;
    let mut pure_red = 0;
    for (a, b) in with_tiles.pixels().zip(plain.pixels()) {
        if a != b {
            differs_from_plain += 1;
        }
        if a.0 == [200, 30, 30] {
            pure_red += 1;
        }
    }
    assert!(differs_from_plain > 0, "tiles must be visible");
    assert_eq!(pure_red, 0, "valid data must never be replaced by tiles");
    tiles::reset_for_test();
}

#[test]
fn failed_tiles_fall_back_to_bundled_backdrop() {
    let _guard = serial();
    tiles::reset_for_test();
    tiles::install_config_for_test(memory_only_config());
    let mock = MockTransport::new([0, 0, 0], true);
    tiles::install_transport_for_test(mock.clone());
    let slice = sample_slice();

    let bundled = render(&slice, true);
    tiles::set_active(Some(tiles::preset::PresetId::Osm));
    let _ = render(&slice, false);
    wait_for_tiles(5_000);
    let degraded = render(&slice, false);
    assert_eq!(
        degraded.as_raw(),
        bundled.as_raw(),
        "missing tiles must reveal the bundled backdrop unchanged"
    );
    tiles::reset_for_test();
}

/// Colors tiles by provider host so one stable transport serves both styles.
struct HostColorTransport {
    calls: Mutex<Vec<String>>,
}

impl TileTransport for HostColorTransport {
    fn fetch(&self, url: &str, _user_agent: &str) -> Result<Vec<u8>, String> {
        self.calls.lock().unwrap().push(url.to_owned());
        let rgb = if url.contains("cartocdn") {
            [30, 30, 200]
        } else {
            [200, 30, 30]
        };
        let image = image::RgbImage::from_pixel(256, 256, image::Rgb(rgb));
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgb8(image)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .map_err(|error| error.to_string())?;
        Ok(bytes)
    }
}

#[test]
fn switching_preset_never_reuses_previous_style_tiles() {
    let _guard = serial();
    tiles::reset_for_test();
    tiles::install_config_for_test(memory_only_config());
    let transport = Arc::new(HostColorTransport {
        calls: Mutex::new(Vec::new()),
    });
    tiles::install_transport_for_test(transport.clone());
    let slice = sample_slice();
    tiles::set_active(Some(tiles::preset::PresetId::Osm));
    let _ = render(&slice, false);
    wait_for_tiles(5_000);
    let osm_image = render(&slice, false);

    tiles::set_active(Some(tiles::preset::PresetId::Positron));
    let _ = render(&slice, false);
    wait_for_tiles(5_000);
    let positron_image = render(&slice, false);
    assert_ne!(osm_image.as_raw(), positron_image.as_raw());
    let calls = transport.calls.lock().unwrap();
    assert!(
        calls.iter().any(|url| url.contains("cartocdn")),
        "new preset must fetch its own tiles"
    );
    tiles::reset_for_test();
}

#[test]
fn offline_restart_reuses_cached_tiles_without_network() {
    let _guard = serial();
    tiles::reset_for_test();
    let dir = tempfile::tempdir().unwrap();
    let config = tiles::TileConfig::from_lookup(|name| match name {
        "NCVIEW_TILE_CACHE_DIR" => Some(dir.path().to_string_lossy().into_owned()),
        "NCVIEW_TILE_CACHE_MB" => Some("4".to_owned()),
        _ => None,
    });
    tiles::install_config_for_test(config.clone());
    let mock = MockTransport::new([40, 120, 200], false);
    tiles::install_transport_for_test(mock.clone());
    let slice = sample_slice();
    tiles::set_active(Some(tiles::preset::PresetId::Osm));
    let _ = render(&slice, false);
    wait_for_tiles(5_000);
    let online_image = render(&slice, false);
    assert!(dir.path().join("osm").exists(), "tiles must be cached");
    let online_calls = mock.call_count();
    assert!(online_calls > 0);

    // Simulate restart with no network: fresh service, failing transport,
    // same cache directory. Cached tiles must render unchanged.
    tiles::reset_for_test();
    tiles::install_config_for_test(config);
    let offline = MockTransport::new([0, 0, 0], true);
    tiles::install_transport_for_test(offline.clone());
    tiles::set_active(Some(tiles::preset::PresetId::Osm));
    let _ = render(&slice, false);
    wait_for_tiles(5_000);
    let offline_image = render(&slice, false);
    assert_eq!(
        online_image.as_raw(),
        offline_image.as_raw(),
        "cached region must render identically offline"
    );
    tiles::reset_for_test();
}

#[test]
fn export_uses_loaded_tiles_without_triggering_fetches() {
    let _guard = serial();
    tiles::reset_for_test();
    tiles::install_config_for_test(memory_only_config());
    let mock = MockTransport::new([70, 90, 110], false);
    tiles::install_transport_for_test(mock.clone());
    let slice = sample_slice();
    tiles::set_active(Some(tiles::preset::PresetId::Osm));
    let _ = render(&slice, false);
    wait_for_tiles(5_000);
    let calls_before = mock.call_count();
    assert!(calls_before > 0);

    tiles::pause_fetches(true);
    let _ = render(&slice, false);
    tiles::poll();
    assert_eq!(mock.call_count(), calls_before, "export must not fetch");
    let attribution = tiles::export_attribution();
    tiles::pause_fetches(false);
    let (preset, text, source) = attribution.expect("tiles contributed pixels");
    assert_eq!(preset, "osm");
    assert_eq!(text, "© OpenStreetMap contributors");
    assert_eq!(source, "tile.openstreetmap.org");
    tiles::reset_for_test();
}

#[test]
fn coarse_grid_with_tiles_renders_at_surface_resolution_not_source_cap() {
    use ncview_rs::render::raster::rgb_raster_with_options_for_view;
    let _guard = serial();
    tiles::reset_for_test();
    tiles::install_config_for_test(memory_only_config());
    let mock = MockTransport::new([120, 120, 120], false);
    tiles::install_transport_for_test(mock.clone());
    let slice = sample_slice(); // 8x8 source

    // Tiles off: scientific cap preserved (never upsample).
    let capped = rgb_raster_with_options_for_view(
        &slice,
        Palette::Viridis,
        Some((0.0, 63.0)),
        None,
        false,
        ScaleMode::Linear,
        64,
        64,
        None,
    );
    assert_eq!(capped.dimensions(), (8, 8));

    // Tiles on: full surface resolution so the basemap is not block-upscaled.
    tiles::set_active(Some(tiles::preset::PresetId::Osm));
    let _ = rgb_raster_with_options_for_view(
        &slice,
        Palette::Viridis,
        Some((0.0, 63.0)),
        None,
        false,
        ScaleMode::Linear,
        64,
        64,
        None,
    );
    wait_for_tiles(5_000);
    let full = rgb_raster_with_options_for_view(
        &slice,
        Palette::Viridis,
        Some((0.0, 63.0)),
        None,
        false,
        ScaleMode::Linear,
        64,
        64,
        None,
    );
    assert_eq!(full.dimensions(), (64, 64));
    // Data stays exact: each 8x8 output block is one source cell's blended
    // color (solid tiles ⇒ uniform block), never interpolated between cells.
    for by in 0..8 {
        for bx in 0..8 {
            let reference = full.get_pixel(bx * 8, by * 8).0;
            for dy in 0..8 {
                for dx in 0..8 {
                    assert_eq!(full.get_pixel(bx * 8 + dx, by * 8 + dy).0, reference);
                }
            }
        }
    }
    tiles::reset_for_test();
}

#[test]
fn export_reuses_loaded_tile_zoom_when_target_resolution_differs() {
    use ncview_rs::render::raster::rgb_raster_with_options_for_view;
    let _guard = serial();
    tiles::reset_for_test();
    tiles::install_config_for_test(memory_only_config());
    let mock = MockTransport::new([190, 40, 20], false);
    tiles::install_transport_for_test(mock.clone());
    let slice = sample_slice();

    // Baseline: active preset, paused, no tiles loaded. This is the bundled
    // fallback that an export must improve on (not merely differ from tiles-off).
    tiles::set_active(Some(tiles::preset::PresetId::Osm));
    tiles::pause_fetches(true);
    let fallback = rgb_raster_with_options_for_view(
        &slice,
        Palette::Viridis,
        Some((0.0, 63.0)),
        None,
        false,
        ScaleMode::Linear,
        80,
        45,
        None,
    );
    tiles::pause_fetches(false);

    // Simulate the high-resolution on-screen path loading a fine tile zoom.
    let _ = rgb_raster_with_options_for_view(
        &slice,
        Palette::Viridis,
        Some((0.0, 63.0)),
        None,
        false,
        ScaleMode::Linear,
        640,
        360,
        None,
    );
    wait_for_tiles(5_000);
    assert!(mock.call_count() > 0);

    // Simulate export: paused fetches plus a different output target. It must
    // use the loaded screen zoom rather than silently falling back.
    let calls_before = mock.call_count();
    tiles::pause_fetches(true);
    let exported = rgb_raster_with_options_for_view(
        &slice,
        Palette::Viridis,
        Some((0.0, 63.0)),
        None,
        false,
        ScaleMode::Linear,
        80,
        45,
        None,
    );
    tiles::pause_fetches(false);
    assert_eq!(mock.call_count(), calls_before, "export must not fetch");

    assert_ne!(
        exported.as_raw(),
        fallback.as_raw(),
        "export must contain loaded tile pixels even when target zoom differs"
    );
    tiles::reset_for_test();
}
