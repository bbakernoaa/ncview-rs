//! Persistent LRU disk cache for fetched tiles.
//!
//! Layout: `<root>/<preset>/<z>/<x>/<y>.png` plus `index.json`
//! (contracts/tile-cache.md). Writes are atomic (temp + rename); corrupt or
//! incompatible entries are discarded and rebuilt from a directory scan.
//! Cache paths and metadata never contain URLs or credentials.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use super::{math::TileCoord, preset::PresetId};
use crate::error::{NcvError, Result};

const FORMAT_VERSION: u32 = 1;
const DEFAULT_TTL_SECS: u64 = 7 * 24 * 3600;
const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IndexEntry {
    preset: String,
    z: u8,
    x: u32,
    y: u32,
    size_bytes: u64,
    last_used: u64,
    fetched_at: u64,
    #[serde(default)]
    etag: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct IndexFile {
    format_version: u32,
    total_bytes: u64,
    entries: Vec<IndexEntry>,
}

/// Bounded persistent tile cache. `limit_bytes == 0` disables disk entirely
/// (session memory only). All failures degrade to cache-miss, never panic.
pub struct TileCache {
    root: PathBuf,
    limit_bytes: u64,
    entries: HashMap<(String, TileCoord), IndexEntry>,
    dirty: bool,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl TileCache {
    pub fn open(root: PathBuf, limit_bytes: u64) -> Self {
        let mut cache = Self {
            root,
            limit_bytes,
            entries: HashMap::new(),
            dirty: false,
        };
        if limit_bytes == 0 {
            return cache;
        }
        let loaded = fs::read_to_string(cache.root.join("index.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<IndexFile>(&text).ok())
            .filter(|index| index.format_version == FORMAT_VERSION);
        match loaded {
            Some(index) => {
                for entry in index.entries {
                    let coord = TileCoord::new(entry.z, entry.x, entry.y);
                    cache.entries.insert((entry.preset.clone(), coord), entry);
                }
            }
            None => cache.rebuild_from_scan(),
        }
        cache
    }

    fn tile_path(&self, preset: PresetId, coord: TileCoord) -> PathBuf {
        self.root
            .join(preset.slug())
            .join(coord.z.to_string())
            .join(coord.x.to_string())
            .join(format!("{}.png", coord.y))
    }

    fn rebuild_from_scan(&mut self) {
        self.entries.clear();
        let Ok(presets) = fs::read_dir(&self.root) else {
            return;
        };
        for preset_dir in presets.filter_map(|e| e.ok()) {
            let preset = preset_dir.file_name().to_string_lossy().into_owned();
            if PresetId::from_env_value(&preset).is_none() {
                continue;
            }
            let Ok(zooms) = fs::read_dir(preset_dir.path()) else {
                continue;
            };
            for zoom_dir in zooms.filter_map(|e| e.ok()) {
                let Ok(z) = zoom_dir.file_name().to_string_lossy().parse::<u8>() else {
                    continue;
                };
                let Ok(xs) = fs::read_dir(zoom_dir.path()) else {
                    continue;
                };
                for x_dir in xs.filter_map(|e| e.ok()) {
                    let Ok(x) = x_dir.file_name().to_string_lossy().parse::<u32>() else {
                        continue;
                    };
                    let Ok(ys) = fs::read_dir(x_dir.path()) else {
                        continue;
                    };
                    for y_file in ys.filter_map(|e| e.ok()) {
                        let name = y_file.file_name().to_string_lossy().into_owned();
                        let Some(stem) = name.strip_suffix(".png") else {
                            continue;
                        };
                        let Ok(y) = stem.parse::<u32>() else {
                            continue;
                        };
                        let Ok(meta) = y_file.metadata() else {
                            continue;
                        };
                        let modified = meta
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                            .map(|d| d.as_secs())
                            .unwrap_or_else(now_secs);
                        let coord = TileCoord::new(z, x, y);
                        self.entries.insert(
                            (preset.clone(), coord),
                            IndexEntry {
                                preset: preset.clone(),
                                z,
                                x: coord.x,
                                y: coord.y,
                                size_bytes: meta.len(),
                                last_used: modified,
                                fetched_at: modified,
                                etag: None,
                            },
                        );
                    }
                }
            }
        }
        self.dirty = true;
    }

    /// Read a cached tile, validating size and PNG signature. Corrupt entries
    /// are discarded (FR-018). Updates LRU recency on success.
    pub fn get(&mut self, preset: PresetId, coord: TileCoord) -> Option<Vec<u8>> {
        if self.limit_bytes == 0 {
            return None;
        }
        let key = (preset.slug().to_owned(), coord);
        let expected = self.entries.get(&key)?.size_bytes;
        let bytes = fs::read(self.tile_path(preset, coord)).ok()?;
        if bytes.len() as u64 != expected || !bytes.starts_with(&PNG_SIGNATURE) {
            self.discard(preset, coord);
            return None;
        }
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.last_used = now_secs();
        }
        self.dirty = true;
        Some(bytes)
    }

    pub fn etag(&self, preset: PresetId, coord: TileCoord) -> Option<String> {
        self.entries
            .get(&(preset.slug().to_owned(), coord))
            .and_then(|entry| entry.etag.clone())
    }

    /// Freshness: default 7-day TTL (OSM policy floor when headers are
    /// unreadable). Stale entries are revalidated online, served offline.
    pub fn is_fresh(&self, preset: PresetId, coord: TileCoord) -> bool {
        self.entries
            .get(&(preset.slug().to_owned(), coord))
            .is_some_and(|entry| now_secs().saturating_sub(entry.fetched_at) < DEFAULT_TTL_SECS)
    }

    pub fn insert(
        &mut self,
        preset: PresetId,
        coord: TileCoord,
        bytes: &[u8],
        etag: Option<String>,
    ) -> Result<()> {
        self.insert_with_protection(preset, coord, bytes, etag, &HashSet::new())
    }

    /// Insert with atomic write, then evict LRU entries beyond the cap while
    /// protecting the currently visible set.
    pub fn insert_with_protection(
        &mut self,
        preset: PresetId,
        coord: TileCoord,
        bytes: &[u8],
        etag: Option<String>,
        protected: &HashSet<(String, TileCoord)>,
    ) -> Result<()> {
        if self.limit_bytes == 0 {
            return Ok(());
        }
        let path = self.tile_path(preset, coord);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| NcvError::TileCache(error.to_string()))?;
        }
        let temp = self.root.join(format!(
            ".tmp-{}-{}-{}-{}",
            std::process::id(),
            coord.z,
            coord.x,
            coord.y
        ));
        fs::write(&temp, bytes).map_err(|error| NcvError::TileCache(error.to_string()))?;
        fs::rename(&temp, &path).map_err(|error| {
            let _ = fs::remove_file(&temp);
            NcvError::TileCache(error.to_string())
        })?;
        let now = now_secs();
        self.entries.insert(
            (preset.slug().to_owned(), coord),
            IndexEntry {
                preset: preset.slug().to_owned(),
                z: coord.z,
                x: coord.x,
                y: coord.y,
                size_bytes: bytes.len() as u64,
                last_used: now,
                fetched_at: now,
                etag,
            },
        );
        self.dirty = true;
        self.evict_to_limit(protected);
        self.flush_index()
    }

    /// Refresh freshness after a 304 revalidation without rewriting bytes.
    pub fn mark_revalidated(&mut self, preset: PresetId, coord: TileCoord) {
        if let Some(entry) = self.entries.get_mut(&(preset.slug().to_owned(), coord)) {
            entry.fetched_at = now_secs();
            entry.last_used = now_secs();
            self.dirty = true;
        }
    }

    pub fn discard(&mut self, preset: PresetId, coord: TileCoord) {
        self.entries.remove(&(preset.slug().to_owned(), coord));
        let _ = fs::remove_file(self.tile_path(preset, coord));
        self.dirty = true;
    }

    fn evict_to_limit(&mut self, protected: &HashSet<(String, TileCoord)>) {
        let mut total: u64 = self.entries.values().map(|e| e.size_bytes).sum();
        if total <= self.limit_bytes {
            return;
        }
        let mut order: Vec<_> = self
            .entries
            .iter()
            .map(|(key, entry)| (entry.last_used, key.clone()))
            .collect();
        order.sort_unstable();
        for (_, key) in order {
            if total <= self.limit_bytes {
                break;
            }
            if protected.contains(&key) {
                continue;
            }
            if let Some(entry) = self.entries.remove(&key) {
                total = total.saturating_sub(entry.size_bytes);
                let path = self
                    .root
                    .join(&entry.preset)
                    .join(entry.z.to_string())
                    .join(entry.x.to_string())
                    .join(format!("{}.png", entry.y));
                let _ = fs::remove_file(path);
            }
        }
        self.dirty = true;
    }

    pub fn total_bytes(&self) -> u64 {
        self.entries.values().map(|entry| entry.size_bytes).sum()
    }

    /// Remove all cached tiles and the index (FR-022 clear action).
    pub fn clear(&mut self) -> Result<()> {
        for preset in PresetId::ALL {
            let _ = fs::remove_dir_all(self.root.join(preset.slug()));
        }
        let _ = fs::remove_file(self.root.join("index.json"));
        self.entries.clear();
        self.dirty = false;
        Ok(())
    }

    fn flush_index(&mut self) -> Result<()> {
        if !self.dirty || self.limit_bytes == 0 {
            return Ok(());
        }
        let index = IndexFile {
            format_version: FORMAT_VERSION,
            total_bytes: self.total_bytes(),
            entries: self.entries.values().cloned().collect(),
        };
        let json = serde_json::to_string(&index)
            .map_err(|error| NcvError::TileCache(error.to_string()))?;
        fs::create_dir_all(&self.root).map_err(|error| NcvError::TileCache(error.to_string()))?;
        let temp = self.root.join(format!(".tmp-index-{}", std::process::id()));
        fs::write(&temp, json).map_err(|error| NcvError::TileCache(error.to_string()))?;
        fs::rename(&temp, self.root.join("index.json"))
            .map_err(|error| NcvError::TileCache(error.to_string()))?;
        self.dirty = false;
        Ok(())
    }

    /// Test support: backdate an entry to exercise TTL behavior.
    #[doc(hidden)]
    pub fn age_entry_for_test(&mut self, preset: PresetId, coord: TileCoord, secs: u64) {
        if let Some(entry) = self.entries.get_mut(&(preset.slug().to_owned(), coord)) {
            entry.fetched_at = entry.fetched_at.saturating_sub(secs);
            entry.last_used = entry.last_used.saturating_sub(secs);
        }
    }
}

impl Drop for TileCache {
    fn drop(&mut self) {
        let _ = self.flush_index();
    }
}
