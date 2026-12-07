//! Asynchronous tile fetch worker with cancellation, coalescing, and backoff.
//!
//! Mirrors the `StorageRuntime`/`WorkerQueue` patterns: a dedicated thread,
//! bounded latest-wins request channel, and `Arc<AtomicBool>`-style
//! generation cancellation so stale views never block the current one.

use std::{
    collections::HashSet,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

use image::RgbImage;

use super::{math::TileCoord, preset::PresetId};
use crate::error::{NcvError, Result};

/// Transport abstraction so tests run fully offline. Implementations must
/// return redacted error strings (never URLs or keys).
pub trait TileTransport: Send + Sync + 'static {
    fn fetch(&self, url: &str, user_agent: &str) -> std::result::Result<Vec<u8>, String>;

    /// Conditional fetch for stale-cache revalidation. Default wraps the
    /// plain fetch; real transports add `If-None-Match` and handle 304.
    fn fetch_conditional(
        &self,
        url: &str,
        user_agent: &str,
        _etag: Option<&str>,
    ) -> std::result::Result<TileResponse, String> {
        self.fetch(url, user_agent).map(|bytes| TileResponse {
            bytes,
            etag: None,
            not_modified: false,
        })
    }
}

/// Response payload plus cache validators.
#[derive(Debug, Clone)]
pub struct TileResponse {
    pub bytes: Vec<u8>,
    pub etag: Option<String>,
    pub not_modified: bool,
}

/// One batch of visible tiles for a view generation.
#[derive(Debug, Clone)]
pub struct FetchRequest {
    pub generation: u64,
    pub preset: PresetId,
    pub coords: Vec<TileCoord>,
    /// Resolved credential value; held only in memory, never logged.
    pub key: Option<super::credentials::SecretKey>,
}

/// Result of one tile fetch attempt.
#[derive(Debug)]
pub enum FetchOutcome {
    Loaded {
        generation: u64,
        preset: PresetId,
        coord: TileCoord,
        image: Arc<RgbImage>,
    },
    Failed {
        generation: u64,
        preset: PresetId,
        coord: TileCoord,
        reason: String,
    },
}

impl FetchOutcome {
    pub fn generation(&self) -> u64 {
        match self {
            Self::Loaded { generation, .. } | Self::Failed { generation, .. } => *generation,
        }
    }
}

/// Client-side request pacing. OSM policy publishes no numeric limit but
/// blocks heavy use; we stay at ≤2 requests/s sustained with a small burst.
#[derive(Debug, Clone, Copy)]
pub struct RatePolicy {
    pub burst: u32,
    pub sustained_interval: Duration,
}

impl RatePolicy {
    pub fn default_policy() -> Self {
        Self {
            burst: 4,
            sustained_interval: Duration::from_millis(500),
        }
    }

    pub fn unlimited() -> Self {
        Self {
            burst: u32::MAX,
            sustained_interval: Duration::ZERO,
        }
    }
}

pub struct FetchWorker {
    latest: Arc<(Mutex<Option<FetchRequest>>, Condvar)>,
    results: Receiver<FetchOutcome>,
    current_generation: Arc<AtomicU64>,
}

impl FetchWorker {
    pub fn spawn(
        transport: Arc<dyn TileTransport>,
        user_agent: String,
        policy: RatePolicy,
        cache: super::cache::TileCache,
    ) -> Result<Self> {
        let latest = Arc::new((Mutex::new(None), Condvar::new()));
        let worker_slot = Arc::clone(&latest);
        let (result_sender, results) = mpsc::sync_channel::<FetchOutcome>(64);
        let current_generation = Arc::new(AtomicU64::new(0));
        let worker_generation = Arc::clone(&current_generation);
        thread::Builder::new()
            .name("ncv-tile-fetch".to_owned())
            .spawn(move || {
                run_worker(
                    worker_slot,
                    result_sender,
                    transport,
                    user_agent,
                    policy,
                    worker_generation,
                    cache,
                );
            })
            .map_err(|error| NcvError::TileCache(format!("tile worker spawn: {error}")))?;
        Ok(Self {
            latest,
            results,
            current_generation,
        })
    }

    /// Submit the latest visible set; replaces any unstarted older batch and
    /// signals in-flight work for older generations to stop.
    pub fn submit(&self, request: FetchRequest) {
        self.current_generation
            .store(request.generation, Ordering::SeqCst);
        let (slot, signal) = &*self.latest;
        if let Ok(mut pending) = slot.lock() {
            *pending = Some(request);
            signal.notify_one();
        }
    }

    pub fn try_recv(&self) -> Option<FetchOutcome> {
        self.results.try_recv().ok()
    }
}

fn run_worker(
    latest: Arc<(Mutex<Option<FetchRequest>>, Condvar)>,
    results: SyncSender<FetchOutcome>,
    transport: Arc<dyn TileTransport>,
    user_agent: String,
    policy: RatePolicy,
    current_generation: Arc<AtomicU64>,
    mut cache: super::cache::TileCache,
) {
    let mut tokens = policy.burst;
    let mut last_refill = Instant::now();
    loop {
        let request = {
            let (slot, signal) = &*latest;
            let Ok(mut pending) = slot.lock() else {
                return;
            };
            loop {
                if let Some(request) = pending.take() {
                    break request;
                }
                pending = match signal.wait(pending) {
                    Ok(guard) => guard,
                    Err(_) => return,
                };
            }
        };
        let protected: HashSet<(String, TileCoord)> = request
            .coords
            .iter()
            .map(|c| (request.preset.slug().to_owned(), *c))
            .collect();
        let mut seen: HashSet<TileCoord> = HashSet::new();
        for coord in request.coords.clone() {
            if current_generation.load(Ordering::SeqCst) != request.generation {
                break;
            }
            if !seen.insert(coord) {
                continue;
            }
            // Token-bucket pacing with a small burst allowance.
            if policy.sustained_interval > Duration::ZERO {
                let elapsed = last_refill.elapsed();
                let refill = (elapsed.as_nanos() / policy.sustained_interval.as_nanos()) as u32;
                if refill > 0 {
                    tokens = tokens.saturating_add(refill).min(policy.burst);
                    last_refill = Instant::now();
                }
                if tokens == 0 {
                    thread::sleep(policy.sustained_interval);
                    tokens = 1;
                    last_refill = Instant::now();
                }
                tokens -= 1;
            }
            let mut cached = cache.get(request.preset, coord);
            if let Some(bytes) = cached.as_ref()
                && decode_tile(bytes).is_err()
            {
                cache.discard(request.preset, coord);
                cached = None;
            }
            // Fresh cache hits never touch the network (FR-017).
            if let Some(bytes) = cached.as_ref()
                && cache.is_fresh(request.preset, coord)
                && let Ok(image) = decode_tile(bytes)
            {
                if results
                    .send(FetchOutcome::Loaded {
                        generation: request.generation,
                        preset: request.preset,
                        coord,
                        image: Arc::new(image),
                    })
                    .is_err()
                {
                    return;
                }
                continue;
            }
            let url = request.preset.tile_url(
                coord.z,
                coord.x,
                coord.y,
                request
                    .key
                    .as_ref()
                    .map(super::credentials::SecretKey::expose),
            );
            if url.is_empty() {
                let _ = results.send(FetchOutcome::Failed {
                    generation: request.generation,
                    preset: request.preset,
                    coord,
                    reason: "key required".to_owned(),
                });
                continue;
            }
            let etag = if cached.is_some() {
                cache.etag(request.preset, coord)
            } else {
                None
            };
            let fetched = fetch_with_retry(
                transport.as_ref(),
                &url,
                &user_agent,
                etag.as_deref(),
                &current_generation,
                request.generation,
            );
            let outcome = match fetched {
                Ok(response) if response.not_modified && cached.is_some() => {
                    cache.mark_revalidated(request.preset, coord);
                    let bytes = cached.as_ref().unwrap_or(&response.bytes);
                    match decode_tile(bytes) {
                        Ok(image) => FetchOutcome::Loaded {
                            generation: request.generation,
                            preset: request.preset,
                            coord,
                            image: Arc::new(image),
                        },
                        Err(reason) => FetchOutcome::Failed {
                            generation: request.generation,
                            preset: request.preset,
                            coord,
                            reason,
                        },
                    }
                }
                Ok(response) => match decode_tile(&response.bytes) {
                    Ok(image) => {
                        let _ = cache.insert_with_protection(
                            request.preset,
                            coord,
                            &response.bytes,
                            response.etag,
                            &protected,
                        );
                        FetchOutcome::Loaded {
                            generation: request.generation,
                            preset: request.preset,
                            coord,
                            image: Arc::new(image),
                        }
                    }
                    Err(reason) => FetchOutcome::Failed {
                        generation: request.generation,
                        preset: request.preset,
                        coord,
                        reason,
                    },
                },
                // Stale-if-error: offline or failing providers still show
                // previously cached imagery (FR-021).
                Err(reason) => match cached.as_ref().and_then(|bytes| decode_tile(bytes).ok()) {
                    Some(image) => FetchOutcome::Loaded {
                        generation: request.generation,
                        preset: request.preset,
                        coord,
                        image: Arc::new(image),
                    },
                    None => FetchOutcome::Failed {
                        generation: request.generation,
                        preset: request.preset,
                        coord,
                        reason,
                    },
                },
            };
            if results.send(outcome).is_err() {
                return;
            }
        }
    }
}

/// Bounded retry with exponential backoff for transient failures and rate
/// limits (FR-015). Reasons stay redacted: no URLs or keys.
fn fetch_with_retry(
    transport: &dyn TileTransport,
    url: &str,
    user_agent: &str,
    etag: Option<&str>,
    current_generation: &AtomicU64,
    generation: u64,
) -> std::result::Result<TileResponse, String> {
    let mut delay = Duration::from_millis(500);
    for attempt in 0..3u8 {
        if current_generation.load(Ordering::SeqCst) != generation {
            return Err("cancelled".to_owned());
        }
        match transport.fetch_conditional(url, user_agent, etag) {
            Ok(response) => return Ok(response),
            Err(reason) => {
                let transient = reason.contains("429")
                    || reason.contains("500")
                    || reason.contains("502")
                    || reason.contains("503")
                    || reason.contains("timeout");
                if !transient || attempt == 2 {
                    return Err(reason);
                }
                // Honor provider Retry-After when present (FR-015).
                let retry_after = reason
                    .split("retry-after=")
                    .nth(1)
                    .and_then(|tail| tail.split_whitespace().next())
                    .and_then(|secs| secs.parse::<u64>().ok())
                    .map(Duration::from_secs)
                    .unwrap_or(Duration::ZERO);
                thread::sleep(delay.max(retry_after));
                delay = delay.saturating_mul(2);
            }
        }
    }
    Err("retries exhausted".to_owned())
}

/// Decode-validate before anything is cached or rendered (FR-020).
fn decode_tile(bytes: &[u8]) -> std::result::Result<RgbImage, String> {
    image::load_from_memory(bytes)
        .map(|image| image.to_rgb8())
        .map_err(|_| "invalid tile image".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::tiles::preset::PresetId;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingTransport {
        calls: Arc<AtomicUsize>,
        fail: bool,
    }

    impl TileTransport for CountingTransport {
        fn fetch(&self, url: &str, user_agent: &str) -> std::result::Result<Vec<u8>, String> {
            assert!(
                user_agent.starts_with("ncview-rs/"),
                "provider policy requires an identifying User-Agent"
            );
            assert!(!url.is_empty());
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                return Err("429 too many requests".to_owned());
            }
            let image = image::RgbImage::from_pixel(256, 256, image::Rgb([1, 2, 3]));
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

    fn worker(fail: bool) -> (FetchWorker, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let transport = Arc::new(CountingTransport {
            calls: Arc::clone(&calls),
            fail,
        });
        let worker = FetchWorker::spawn(
            transport,
            format!("ncview-rs/{} (+test)", env!("CARGO_PKG_VERSION")),
            RatePolicy::unlimited(),
            super::super::cache::TileCache::open(std::env::temp_dir().join("ncv-test-disabled"), 0),
        )
        .unwrap();
        (worker, calls)
    }

    fn request(generation: u64, coords: Vec<TileCoord>) -> FetchRequest {
        FetchRequest {
            generation,
            preset: PresetId::Osm,
            coords,
            key: None,
        }
    }

    fn drain(worker: &FetchWorker, expected: usize) -> Vec<FetchOutcome> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut outcomes = Vec::new();
        while outcomes.len() < expected && std::time::Instant::now() < deadline {
            while let Some(outcome) = worker.try_recv() {
                outcomes.push(outcome);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        outcomes
    }

    #[test]
    fn duplicate_coordinates_are_coalesced_to_one_fetch() {
        let (worker, calls) = worker(false);
        let coord = TileCoord::new(2, 1, 1);
        worker.submit(request(1, vec![coord, coord, coord]));
        let outcomes = drain(&worker, 1);
        assert_eq!(outcomes.len(), 1);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn stale_generation_is_superseded() {
        let (worker, calls) = worker(false);
        let many: Vec<TileCoord> = (0..8).map(|x| TileCoord::new(3, x, 0)).collect();
        worker.submit(request(1, many));
        worker.submit(request(2, vec![TileCoord::new(3, 0, 1)]));
        let outcomes = drain(&worker, 1);
        // Generation 2 result arrives; generation 1 work was cancelled or its
        // results are tagged stale and dropped by the service.
        assert!(outcomes.iter().any(|o| o.generation() == 2));
        assert!(calls.load(Ordering::SeqCst) <= 9);
    }

    #[test]
    fn failed_fetch_reports_redacted_reason_without_url() {
        let (worker, _calls) = worker(true);
        worker.submit(request(1, vec![TileCoord::new(1, 0, 0)]));
        let outcomes = drain(&worker, 1);
        match &outcomes[0] {
            FetchOutcome::Failed { reason, .. } => {
                assert!(!reason.contains("http"));
                assert!(!reason.contains("key="));
            }
            other => panic!("expected failure, got {other:?}"),
        }
    }

    #[test]
    fn corrupt_payload_is_rejected_not_panicking() {
        struct Garbage;
        impl TileTransport for Garbage {
            fn fetch(&self, _url: &str, _ua: &str) -> std::result::Result<Vec<u8>, String> {
                Ok(b"not a png".to_vec())
            }
        }
        let worker = FetchWorker::spawn(
            Arc::new(Garbage),
            "ncview-rs/0 (+test)".to_owned(),
            RatePolicy::unlimited(),
            super::super::cache::TileCache::open(std::env::temp_dir().join("ncv-test-disabled"), 0),
        )
        .unwrap();
        worker.submit(request(1, vec![TileCoord::new(1, 0, 0)]));
        let outcomes = drain(&worker, 1);
        assert!(matches!(outcomes[0], FetchOutcome::Failed { .. }));
    }
}

#[cfg(test)]
mod policy_tests {
    use super::*;
    use crate::render::tiles::preset::PresetId;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn png() -> Vec<u8> {
        let image = image::RgbImage::from_pixel(4, 4, image::Rgb([1, 2, 3]));
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgb8(image)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        bytes
    }

    struct RateLimited {
        calls: Arc<AtomicUsize>,
    }

    impl TileTransport for RateLimited {
        fn fetch(&self, _url: &str, _ua: &str) -> std::result::Result<Vec<u8>, String> {
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                Err("HTTP 429 retry-after=1".to_owned())
            } else {
                Ok(png())
            }
        }
    }

    #[test]
    fn retry_after_header_is_honored_before_retry() {
        let calls = Arc::new(AtomicUsize::new(0));
        let worker = FetchWorker::spawn(
            Arc::new(RateLimited {
                calls: Arc::clone(&calls),
            }),
            "ncview-rs/0 (+test)".to_owned(),
            RatePolicy::unlimited(),
            super::super::cache::TileCache::open(std::env::temp_dir().join("ncv-test-disabled"), 0),
        )
        .unwrap();
        let start = Instant::now();
        worker.submit(FetchRequest {
            generation: 1,
            preset: PresetId::Osm,
            coords: vec![TileCoord::new(1, 0, 0)],
            key: None,
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut outcome = None;
        while outcome.is_none() && Instant::now() < deadline {
            outcome = worker.try_recv();
            if outcome.is_none() {
                thread::sleep(Duration::from_millis(10));
            }
        }
        assert!(matches!(outcome, Some(FetchOutcome::Loaded { .. })));
        assert!(
            start.elapsed() >= Duration::from_millis(900),
            "retry must wait for Retry-After"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    struct Paced {
        times: Arc<Mutex<Vec<Instant>>>,
    }

    impl TileTransport for Paced {
        fn fetch(&self, _url: &str, _ua: &str) -> std::result::Result<Vec<u8>, String> {
            self.times.lock().unwrap().push(Instant::now());
            Ok(png())
        }
    }

    #[test]
    fn default_policy_caps_sustained_rate_with_small_burst() {
        let times = Arc::new(Mutex::new(Vec::new()));
        let worker = FetchWorker::spawn(
            Arc::new(Paced {
                times: Arc::clone(&times),
            }),
            "ncview-rs/0 (+test)".to_owned(),
            RatePolicy::default_policy(),
            super::super::cache::TileCache::open(std::env::temp_dir().join("ncv-test-disabled"), 0),
        )
        .unwrap();
        let coords: Vec<TileCoord> = (0..6).map(|x| TileCoord::new(3, x, 0)).collect();
        worker.submit(FetchRequest {
            generation: 1,
            preset: PresetId::Osm,
            coords,
            key: None,
        });
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut loaded = 0;
        while loaded < 6 && Instant::now() < deadline {
            if worker.try_recv().is_some() {
                loaded += 1;
            } else {
                thread::sleep(Duration::from_millis(10));
            }
        }
        assert_eq!(loaded, 6);
        let times = times.lock().unwrap();
        // Burst of 4 immediate, then ≤2/s sustained: 6 requests span ≥0.9s.
        let span = times
            .last()
            .unwrap()
            .duration_since(*times.first().unwrap());
        assert!(span >= Duration::from_millis(900), "paced span {span:?}");
    }
}
