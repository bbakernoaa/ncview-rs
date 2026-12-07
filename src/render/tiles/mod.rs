//! Optional streamed raster map tile backdrop (Web Mercator XYZ).
//!
//! Presentation layer only: tiles composite beneath the scientific raster
//! through the existing backdrop blend path and never classify or mask data.
//! Disabled by default; no network activity until the user opts in.

pub mod cache;
pub mod credentials;
pub mod fetch;
pub mod math;
pub mod mosaic;
pub mod preset;

use std::path::PathBuf;

use preset::PresetId;

/// Runtime tile configuration parsed from `NCVIEW_*` environment variables.
/// Absent configuration means the feature stays fully off.
#[derive(Debug, Clone)]
pub struct TileConfig {
    /// Preset requested at startup via `NCVIEW_MAP_TILES` (`off` ⇒ `None`).
    pub startup_preset: Option<PresetId>,
    /// One-line warning for an unrecognized `NCVIEW_MAP_TILES` value.
    pub warning: Option<String>,
    /// Persistent cache root (override → XDG → HOME → temp).
    pub cache_dir: PathBuf,
    /// Disk cache cap in bytes; `0` disables disk caching (memory only).
    pub cache_limit_bytes: u64,
    /// Identifying User-Agent required by tile provider policies.
    pub user_agent: String,
}

impl TileConfig {
    pub fn from_env() -> Self {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Deterministic constructor for tests and callers that snapshot env.
    pub fn from_lookup<F>(get: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let raw = get("NCVIEW_MAP_TILES");
        let startup_preset = raw.as_deref().and_then(PresetId::from_env_value);
        let warning = match raw.as_deref() {
            Some(value)
                if startup_preset.is_none()
                    && !value.trim().eq_ignore_ascii_case("off")
                    && !value.trim().is_empty() =>
            {
                Some(format!(
                    "NCVIEW_MAP_TILES={value} not recognized; tile backdrop stays off"
                ))
            }
            _ => None,
        };
        let cache_limit_bytes = get("NCVIEW_TILE_CACHE_MB")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(256)
            .saturating_mul(1024 * 1024);
        Self {
            startup_preset,
            warning,
            cache_dir: cache_dir_from_lookup(&get),
            cache_limit_bytes,
            user_agent: get("NCVIEW_TILE_USER_AGENT").unwrap_or_else(|| {
                format!(
                    "ncview-rs/{} (+https://github.com/bbakernoaa/ncview-rs)",
                    env!("CARGO_PKG_VERSION")
                )
            }),
        }
    }
}

fn cache_dir_from_lookup<F>(get: &F) -> PathBuf
where
    F: Fn(&str) -> Option<String>,
{
    if let Some(dir) = get("NCVIEW_TILE_CACHE_DIR") {
        return PathBuf::from(dir);
    }
    if let Some(dir) = get("XDG_CACHE_HOME") {
        return PathBuf::from(dir).join("ncview").join("tiles");
    }
    if let Some(home) = get("HOME") {
        return PathBuf::from(home)
            .join(".cache")
            .join("ncview")
            .join("tiles");
    }
    std::env::temp_dir().join("ncview").join("tiles")
}

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex, OnceLock},
};

use image::RgbImage;

use crate::data::slice::CoordinateGrid;
use crate::render::colors::Palette;

pub use fetch::TileTransport;
use fetch::{FetchOutcome, FetchRequest, FetchWorker, RatePolicy};
use math::TileCoord;

/// Production transport: reqwest on a private tokio runtime. The ring TLS
/// provider is installed idempotently (same pattern as object_store).
struct ReqwestTransport {
    runtime: tokio::runtime::Runtime,
    client: reqwest::Client,
}

impl ReqwestTransport {
    fn new(user_agent: &str) -> Option<Self> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .ok()?;
        let client = reqwest::Client::builder()
            .user_agent(user_agent)
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .ok()?;
        Some(Self { runtime, client })
    }
}

impl TileTransport for ReqwestTransport {
    fn fetch(&self, url: &str, user_agent: &str) -> Result<Vec<u8>, String> {
        self.fetch_conditional(url, user_agent, None)
            .map(|response| response.bytes)
    }

    fn fetch_conditional(
        &self,
        url: &str,
        _user_agent: &str,
        etag: Option<&str>,
    ) -> std::result::Result<fetch::TileResponse, String> {
        self.runtime.block_on(async {
            let mut request = self.client.get(url);
            if let Some(etag) = etag {
                request = request.header(reqwest::header::IF_NONE_MATCH, etag);
            }
            let response = request
                .send()
                .await
                .map_err(|error| redacted_transport_error(&error))?;
            let status = response.status();
            if status == reqwest::StatusCode::NOT_MODIFIED {
                return Ok(fetch::TileResponse {
                    bytes: Vec::new(),
                    etag: etag.map(str::to_owned),
                    not_modified: true,
                });
            }
            if !status.is_success() {
                if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                    let retry_after = response
                        .headers()
                        .get(reqwest::header::RETRY_AFTER)
                        .and_then(|value| value.to_str().ok())
                        .and_then(|value| value.parse::<u64>().ok());
                    return Err(match retry_after {
                        Some(secs) => format!("HTTP 429 retry-after={secs}"),
                        None => "HTTP 429".to_owned(),
                    });
                }
                return Err(format!("HTTP {}", status.as_u16()));
            }
            let etag = response
                .headers()
                .get(reqwest::header::ETAG)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            let bytes = response
                .bytes()
                .await
                .map_err(|error| redacted_transport_error(&error))?;
            Ok(fetch::TileResponse {
                bytes: bytes.to_vec(),
                etag,
                not_modified: false,
            })
        })
    }
}

/// Error strings must never carry URLs or keys (FR-008).
fn redacted_transport_error(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "timeout".to_owned()
    } else if error.is_connect() {
        "connection failed".to_owned()
    } else if error.is_decode() {
        "response decode failed".to_owned()
    } else {
        "request failed".to_owned()
    }
}

struct Service {
    worker: FetchWorker,
    memory: HashMap<(PresetId, TileCoord), Arc<RgbImage>>,
    order: VecDeque<(PresetId, TileCoord)>,
    pending: HashSet<(PresetId, TileCoord)>,
    last_submitted: Option<(PresetId, Vec<TileCoord>)>,
    generation: u64,
    revision: u64,
    failed: usize,
    last_error: Option<String>,
    offline: bool,
    config: TileConfig,
}

const MEMORY_TILE_CAP: usize = 512;

fn service_slot() -> &'static Mutex<Option<Service>> {
    static SLOT: OnceLock<Mutex<Option<Service>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn active_slot() -> &'static Mutex<Option<PresetId>> {
    static SLOT: OnceLock<Mutex<Option<PresetId>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn transport_override() -> &'static Mutex<Option<Arc<dyn TileTransport>>> {
    static SLOT: OnceLock<Mutex<Option<Arc<dyn TileTransport>>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn config_override() -> &'static Mutex<Option<TileConfig>> {
    static SLOT: OnceLock<Mutex<Option<TileConfig>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// Sync the active preset from UI state. `None` disables all tile activity.
pub fn set_active(preset: Option<PresetId>) {
    if let Ok(mut active) = active_slot().lock() {
        *active = preset;
    }
}

pub fn active_preset() -> Option<PresetId> {
    active_slot().lock().ok().and_then(|guard| *guard)
}

/// Render the tile backdrop for the current view, or `None` when inactive.
/// Synchronous and non-blocking: only already-loaded tiles are composited;
/// missing tiles are queued for the fetch worker and the bundled backdrop
/// fills the holes until they arrive.
pub fn backdrop(
    width: usize,
    height: usize,
    coordinates: Option<&CoordinateGrid>,
    palette: &Palette,
) -> Option<Arc<RgbImage>> {
    let preset = active_preset()?;
    let width = width.max(1);
    let height = height.max(1);
    let extent = mosaic::extent(coordinates);
    let requested_zoom = math::select_zoom(
        extent.lon_span(),
        width,
        preset.min_zoom(),
        preset.max_zoom(),
    );
    let mut slot = service_slot().lock().ok()?;
    let service = slot.get_or_insert_with(new_service);
    // Exports deliberately pause fetches. Recompute their target zoom from
    // already-loaded tiles of the active preset so an export does not
    // silently fall back just because its pixel dimensions select a
    // different zoom than the live terminal view.
    let zoom = if FETCH_PAUSED.load(std::sync::atomic::Ordering::SeqCst) {
        service
            .memory
            .keys()
            .filter(|(loaded_preset, _)| *loaded_preset == preset)
            .map(|(_, coord)| coord.z)
            .min_by_key(|loaded| loaded.abs_diff(requested_zoom))
            .unwrap_or(requested_zoom)
    } else {
        requested_zoom
    };
    let coords = math::visible_tiles(
        extent.min_lon,
        extent.max_lon,
        extent.min_lat,
        extent.max_lat,
        zoom,
    );
    // Submit only when the visible set changes so repeated frames do not
    // cancel in-flight fetches for the same view.
    let changed = service
        .last_submitted
        .as_ref()
        .is_none_or(|(p, c)| *p != preset || *c != coords);
    if changed && !FETCH_PAUSED.load(std::sync::atomic::Ordering::SeqCst) {
        let misses: Vec<TileCoord> = coords
            .iter()
            .copied()
            .filter(|coord| {
                !service.memory.contains_key(&(preset, *coord))
                    && !service.pending.contains(&(preset, *coord))
            })
            .collect();
        service.generation += 1;
        if !misses.is_empty() {
            for coord in &misses {
                service.pending.insert((preset, *coord));
            }
            service.worker.submit(FetchRequest {
                generation: service.generation,
                preset,
                coords: misses,
                key: credentials::key_for(preset),
            });
        }
        service.last_submitted = Some((preset, coords.clone()));
    }
    let tiles: HashMap<TileCoord, Arc<RgbImage>> = coords
        .iter()
        .filter_map(|coord| {
            service
                .memory
                .get(&(preset, *coord))
                .map(|image| (*coord, Arc::clone(image)))
        })
        .collect();
    let detail = crate::render::landmask::detail_for_grid(coordinates);
    let base = crate::render::map_background::render_with_palette_cached(
        width,
        height,
        coordinates,
        detail,
        palette,
    );
    Some(Arc::new(mosaic::composite(&base, &tiles, extent, zoom)))
}

fn new_service() -> Service {
    let config = config_override()
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
        .unwrap_or_else(TileConfig::from_env);
    let transport: Arc<dyn TileTransport> = transport_override()
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
        .unwrap_or_else(|| {
            ReqwestTransport::new(&config.user_agent)
                .map(|transport| Arc::new(transport) as Arc<dyn TileTransport>)
                .unwrap_or_else(|| Arc::new(OfflineTransport))
        });
    let cache = cache::TileCache::open(config.cache_dir.clone(), config.cache_limit_bytes);
    let worker = FetchWorker::spawn(
        transport,
        config.user_agent.clone(),
        RatePolicy::default_policy(),
        cache,
    )
    .unwrap_or_else(|_| {
        // A spawn failure must never take the viewer down; the offline
        // transport keeps the backdrop on the bundled fallback.
        FetchWorker::spawn(
            Arc::new(OfflineTransport),
            config.user_agent.clone(),
            RatePolicy::unlimited(),
            cache::TileCache::open(config.cache_dir.clone(), 0),
        )
        .expect("offline tile worker thread should spawn")
    });
    Service {
        worker,
        memory: HashMap::new(),
        order: VecDeque::new(),
        pending: HashSet::new(),
        last_submitted: None,
        generation: 0,
        revision: 0,
        failed: 0,
        last_error: None,
        offline: false,
        config,
    }
}

struct OfflineTransport;

impl TileTransport for OfflineTransport {
    fn fetch(&self, _url: &str, _user_agent: &str) -> Result<Vec<u8>, String> {
        Err("connection failed".to_owned())
    }
}

/// Drain completed fetches into the memory tier. Returns true when new
/// imagery arrived (the caller should invalidate its render cache).
pub fn poll() -> bool {
    let Ok(mut slot) = service_slot().lock() else {
        return false;
    };
    let Some(service) = slot.as_mut() else {
        return false;
    };
    let mut changed = false;
    while let Some(outcome) = service.worker.try_recv() {
        match outcome {
            FetchOutcome::Loaded {
                generation,
                preset,
                coord,
                image,
            } => {
                service.pending.remove(&(preset, coord));
                if generation != service.generation {
                    continue;
                }
                service.memory.insert((preset, coord), image);
                service.order.push_back((preset, coord));
                while service.order.len() > MEMORY_TILE_CAP {
                    if let Some(evicted) = service.order.pop_front() {
                        service.memory.remove(&evicted);
                    }
                }
                service.offline = false;
                service.revision += 1;
                changed = true;
            }
            FetchOutcome::Failed {
                generation,
                preset,
                coord,
                reason,
            } => {
                service.pending.remove(&(preset, coord));
                if generation != service.generation {
                    continue;
                }
                service.failed += 1;
                service.offline = reason.contains("connection") || reason.contains("timeout");
                service.last_error = Some(reason);
                service.revision += 1;
                changed = true;
            }
        }
    }
    changed
}

/// Number of tiles currently loaded in memory (any preset).
pub fn loaded_count() -> usize {
    service_slot()
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().map(|service| service.memory.len()))
        .unwrap_or(0)
}

/// Basemap provenance for exports: `Some` only when the active preset
/// actually contributed loaded tiles.
pub fn export_attribution() -> Option<(&'static str, &'static str, &'static str)> {
    let preset = active_preset()?;
    if loaded_count() == 0 {
        return None;
    }
    Some((preset.slug(), preset.attribution(), preset.source_host()))
}

/// Pause new fetch submissions (used while building exports so exporting
/// never triggers network traffic).
pub fn pause_fetches(paused: bool) {
    FETCH_PAUSED.store(paused, std::sync::atomic::Ordering::SeqCst);
}

static FETCH_PAUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Monotonic counter of tile state changes; included in render cache keys.
pub fn revision() -> u64 {
    service_slot()
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().map(|service| service.revision))
        .unwrap_or(0)
}

pub fn pending_count() -> usize {
    service_slot()
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().map(|service| service.pending.len()))
        .unwrap_or(0)
}

/// One-line status for the status bar; never contains URLs or keys.
pub fn status_line() -> Option<String> {
    let preset = active_preset()?;
    let slot = service_slot().lock().ok()?;
    let Some(service) = slot.as_ref() else {
        return Some(format!("tiles: {} (starting)", preset.slug()));
    };
    let state = if service.pending.is_empty() && service.failed == 0 {
        "ready".to_owned()
    } else if service.offline {
        "offline".to_owned()
    } else if !service.pending.is_empty() {
        format!("loading {}", service.pending.len())
    } else {
        format!(
            "error: {}",
            service.last_error.as_deref().unwrap_or("unknown")
        )
    };
    Some(format!("tiles: {} ({state})", preset.slug()))
}

/// Test support: install an offline mock transport before first use.
#[doc(hidden)]
pub fn install_transport_for_test(transport: Arc<dyn TileTransport>) {
    if let Ok(mut slot) = transport_override().lock() {
        *slot = Some(transport);
    }
}

/// Test support: install a deterministic configuration before first use.
#[doc(hidden)]
pub fn install_config_for_test(config: TileConfig) {
    if let Ok(mut slot) = config_override().lock() {
        *slot = Some(config);
    }
}

/// Test support: drop all tile state (active preset, service, overrides).
#[doc(hidden)]
pub fn reset_for_test() {
    set_active(None);
    if let Ok(mut slot) = service_slot().lock() {
        *slot = None;
    }
    if let Ok(mut slot) = transport_override().lock() {
        *slot = None;
    }
    if let Ok(mut slot) = config_override().lock() {
        *slot = None;
    }
}

/// Drop loaded tiles and pending work; the next view refetches on demand.
/// Disk cache removal is added with the persistent cache (US4).
pub fn clear_cache() {
    let mut config = TileConfig::from_env();
    if let Ok(mut slot) = service_slot().lock()
        && let Some(service) = slot.as_mut()
    {
        config = service.config.clone();
        service.memory.clear();
        service.order.clear();
        service.pending.clear();
        service.last_submitted = None;
        service.failed = 0;
        service.last_error = None;
        service.revision += 1;
    }
    let mut disk = cache::TileCache::open(config.cache_dir, config.cache_limit_bytes);
    let _ = disk.clear();
}

/// Cache location and current disk usage for the status/help surfaces.
pub fn cache_summary() -> (PathBuf, u64) {
    let config = TileConfig::from_env();
    let disk = cache::TileCache::open(config.cache_dir.clone(), config.cache_limit_bytes);
    (config.cache_dir, disk.total_bytes())
}

#[cfg(test)]
mod config_tests {
    use super::TileConfig;
    use crate::render::tiles::preset::PresetId;
    use std::collections::HashMap;

    fn config_with(entries: &[(&str, &str)]) -> TileConfig {
        let map: HashMap<String, String> = entries
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        TileConfig::from_lookup(|name| map.get(name).cloned())
    }

    #[test]
    fn startup_preset_parses_known_values() {
        for (value, expected) in [
            ("osm", PresetId::Osm),
            ("positron", PresetId::Positron),
            ("maptiler-basic", PresetId::MapTilerBasic),
            ("maptiler-fiord", PresetId::MapTilerFiord),
        ] {
            let config = config_with(&[("NCVIEW_MAP_TILES", value)]);
            assert_eq!(config.startup_preset, Some(expected));
            assert!(config.warning.is_none());
        }
    }

    #[test]
    fn off_and_absent_mean_disabled() {
        assert_eq!(config_with(&[]).startup_preset, None);
        assert_eq!(
            config_with(&[("NCVIEW_MAP_TILES", "off")]).startup_preset,
            None
        );
    }

    #[test]
    fn invalid_value_disables_with_warning_never_fatal() {
        let config = config_with(&[("NCVIEW_MAP_TILES", "google-maps")]);
        assert_eq!(config.startup_preset, None);
        assert!(config.warning.is_some());
    }

    #[test]
    fn cache_limit_defaults_to_256_mib_and_zero_disables_disk() {
        let config = config_with(&[]);
        assert_eq!(config.cache_limit_bytes, 256 * 1024 * 1024);
        let config = config_with(&[("NCVIEW_TILE_CACHE_MB", "0")]);
        assert_eq!(config.cache_limit_bytes, 0);
        let config = config_with(&[("NCVIEW_TILE_CACHE_MB", "4")]);
        assert_eq!(config.cache_limit_bytes, 4 * 1024 * 1024);
        let config = config_with(&[("NCVIEW_TILE_CACHE_MB", "-3")]);
        assert_eq!(config.cache_limit_bytes, 256 * 1024 * 1024);
    }

    #[test]
    fn cache_dir_chain_prefers_override_then_xdg_then_home() {
        let config = config_with(&[
            ("NCVIEW_TILE_CACHE_DIR", "/tmp/override"),
            ("XDG_CACHE_HOME", "/xdg"),
            ("HOME", "/home/user"),
        ]);
        assert_eq!(config.cache_dir.to_str().unwrap(), "/tmp/override");
        let config = config_with(&[("XDG_CACHE_HOME", "/xdg"), ("HOME", "/home/user")]);
        assert_eq!(config.cache_dir.to_str().unwrap(), "/xdg/ncview/tiles");
        let config = config_with(&[("HOME", "/home/user")]);
        assert_eq!(
            config.cache_dir.to_str().unwrap(),
            "/home/user/.cache/ncview/tiles"
        );
        let config = config_with(&[]);
        assert!(config.cache_dir.to_str().unwrap().contains("ncview"));
    }

    #[test]
    fn user_agent_identifies_app_and_version() {
        let config = config_with(&[]);
        assert!(config.user_agent.starts_with("ncview-rs/"));
        assert!(config.user_agent.contains(env!("CARGO_PKG_VERSION")));
        assert!(
            config
                .user_agent
                .contains("github.com/bbakernoaa/ncview-rs")
        );
        let config = config_with(&[("NCVIEW_TILE_USER_AGENT", "test-agent/1.0")]);
        assert_eq!(config.user_agent, "test-agent/1.0");
    }
}
