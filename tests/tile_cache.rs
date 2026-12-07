//! Persistent tile cache contract (contracts/tile-cache.md).
//! Deterministic, tempfile-isolated, no network.

use std::collections::HashSet;

use ncview_rs::render::tiles::cache::TileCache;
use ncview_rs::render::tiles::math::TileCoord;
use ncview_rs::render::tiles::preset::PresetId;

fn png_bytes(rgb: [u8; 3]) -> Vec<u8> {
    let image = image::RgbImage::from_pixel(8, 8, image::Rgb(rgb));
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgb8(image)
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    bytes
}

#[test]
fn insert_get_round_trip_uses_contract_layout() {
    let dir = tempfile::tempdir().unwrap();
    let mut cache = TileCache::open(dir.path().to_path_buf(), 1024 * 1024);
    let coord = TileCoord::new(3, 2, 1);
    let bytes = png_bytes([1, 2, 3]);
    cache
        .insert(PresetId::Osm, coord, &bytes, Some("\"etag\"".into()))
        .unwrap();
    let expected = dir.path().join("osm/3/2/1.png");
    assert!(expected.exists(), "contract path layout");
    assert!(dir.path().join("index.json").exists());
    let got = cache.get(PresetId::Osm, coord).unwrap();
    assert_eq!(got, bytes);
    assert_eq!(
        cache.etag(PresetId::Osm, coord).as_deref(),
        Some("\"etag\"")
    );
    // No temp files left behind (atomic write).
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "tmp"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn corrupt_tile_is_discarded_not_returned() {
    let dir = tempfile::tempdir().unwrap();
    let mut cache = TileCache::open(dir.path().to_path_buf(), 1024 * 1024);
    let coord = TileCoord::new(1, 0, 0);
    cache
        .insert(PresetId::Osm, coord, &png_bytes([9, 9, 9]), None)
        .unwrap();
    std::fs::write(dir.path().join("osm/1/0/0.png"), b"truncated").unwrap();
    assert!(cache.get(PresetId::Osm, coord).is_none());
    // Entry removed from the index as well.
    assert!(cache.etag(PresetId::Osm, coord).is_none());
}

#[test]
fn corrupt_index_rebuilds_from_directory_scan() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut cache = TileCache::open(dir.path().to_path_buf(), 1024 * 1024);
        cache
            .insert(
                PresetId::Osm,
                TileCoord::new(2, 1, 1),
                &png_bytes([1, 1, 1]),
                None,
            )
            .unwrap();
    }
    std::fs::write(dir.path().join("index.json"), b"{corrupt").unwrap();
    let mut cache = TileCache::open(dir.path().to_path_buf(), 1024 * 1024);
    assert!(cache.get(PresetId::Osm, TileCoord::new(2, 1, 1)).is_some());
}

#[test]
fn incompatible_format_version_is_discarded() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut cache = TileCache::open(dir.path().to_path_buf(), 1024 * 1024);
        cache
            .insert(
                PresetId::Osm,
                TileCoord::new(2, 1, 1),
                &png_bytes([1, 1, 1]),
                None,
            )
            .unwrap();
    }
    std::fs::write(
        dir.path().join("index.json"),
        br#"{"format_version":99,"total_bytes":0,"entries":[]}"#,
    )
    .unwrap();
    let mut cache = TileCache::open(dir.path().to_path_buf(), 1024 * 1024);
    // Rebuilt from scan, not trusted from the incompatible index.
    assert!(cache.get(PresetId::Osm, TileCoord::new(2, 1, 1)).is_some());
}

#[test]
fn lru_eviction_respects_cap_and_protected_set() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = png_bytes([4, 5, 6]);
    let tile_size = bytes.len() as u64;
    let mut cache = TileCache::open(dir.path().to_path_buf(), tile_size * 2 + tile_size / 2);
    let a = TileCoord::new(1, 0, 0);
    let b = TileCoord::new(1, 1, 0);
    let c = TileCoord::new(1, 0, 1);
    cache.insert(PresetId::Osm, a, &bytes, None).unwrap();
    cache.insert(PresetId::Osm, b, &bytes, None).unwrap();
    // Touch `a` so `b` becomes least-recently-used.
    cache.get(PresetId::Osm, a);
    let mut protected = HashSet::new();
    protected.insert(("osm".to_owned(), b));
    cache
        .insert_with_protection(PresetId::Osm, c, &bytes, None, &protected)
        .unwrap();
    assert!(cache.total_bytes() <= tile_size * 2 + tile_size / 2);
    // Protected `b` survives; unprotected `a` was evicted first.
    assert!(cache.get(PresetId::Osm, b).is_some());
    assert!(cache.get(PresetId::Osm, c).is_some());
    assert!(cache.get(PresetId::Osm, a).is_none());
}

#[test]
fn zero_limit_disables_disk_entirely() {
    let dir = tempfile::tempdir().unwrap();
    let mut cache = TileCache::open(dir.path().to_path_buf(), 0);
    cache
        .insert(
            PresetId::Osm,
            TileCoord::new(1, 0, 0),
            &png_bytes([1, 1, 1]),
            None,
        )
        .unwrap();
    assert!(cache.get(PresetId::Osm, TileCoord::new(1, 0, 0)).is_none());
    assert!(!dir.path().join("osm").exists());
    assert_eq!(cache.total_bytes(), 0);
}

#[test]
fn clear_removes_tiles_and_index() {
    let dir = tempfile::tempdir().unwrap();
    let mut cache = TileCache::open(dir.path().to_path_buf(), 1024 * 1024);
    cache
        .insert(
            PresetId::Osm,
            TileCoord::new(1, 0, 0),
            &png_bytes([1, 1, 1]),
            None,
        )
        .unwrap();
    cache
        .insert(
            PresetId::Positron,
            TileCoord::new(1, 1, 1),
            &png_bytes([2, 2, 2]),
            None,
        )
        .unwrap();
    cache.clear().unwrap();
    assert_eq!(cache.total_bytes(), 0);
    assert!(cache.get(PresetId::Osm, TileCoord::new(1, 0, 0)).is_none());
    assert!(!dir.path().join("osm").exists());
    assert!(!dir.path().join("positron").exists());
}

#[test]
fn freshness_uses_seven_day_default_ttl() {
    let dir = tempfile::tempdir().unwrap();
    let mut cache = TileCache::open(dir.path().to_path_buf(), 1024 * 1024);
    let coord = TileCoord::new(1, 0, 0);
    cache
        .insert(PresetId::Osm, coord, &png_bytes([1, 1, 1]), None)
        .unwrap();
    assert!(cache.is_fresh(PresetId::Osm, coord));
    cache.age_entry_for_test(PresetId::Osm, coord, 8 * 24 * 3600);
    assert!(!cache.is_fresh(PresetId::Osm, coord));
}

#[test]
fn cache_files_never_contain_credentials() {
    let dir = tempfile::tempdir().unwrap();
    let mut cache = TileCache::open(dir.path().to_path_buf(), 1024 * 1024);
    // MapTiler URLs carry ?key=; the cache stores bytes under preset/z/x/y
    // only. Simulate a keyed preset insert and scan every file.
    cache
        .insert(
            PresetId::MapTilerBasic,
            TileCoord::new(2, 1, 1),
            &png_bytes([7, 7, 7]),
            None,
        )
        .unwrap();
    fn scan(dir: &std::path::Path) {
        for entry in std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.is_dir() {
                scan(&path);
            } else {
                let contents = std::fs::read(&path).unwrap();
                let text = String::from_utf8_lossy(&contents);
                assert!(!text.contains("SUPERSECRET"), "key leaked into {path:?}");
                assert!(!text.contains("key="), "URL leaked into {path:?}");
            }
        }
    }
    scan(dir.path());
}

#[test]
fn presets_are_isolated_in_cache() {
    let dir = tempfile::tempdir().unwrap();
    let mut cache = TileCache::open(dir.path().to_path_buf(), 1024 * 1024);
    let coord = TileCoord::new(2, 1, 1);
    cache
        .insert(PresetId::Osm, coord, &png_bytes([1, 0, 0]), None)
        .unwrap();
    cache
        .insert(PresetId::Positron, coord, &png_bytes([0, 0, 1]), None)
        .unwrap();
    assert_ne!(
        cache.get(PresetId::Osm, coord).unwrap(),
        cache.get(PresetId::Positron, coord).unwrap()
    );
}
