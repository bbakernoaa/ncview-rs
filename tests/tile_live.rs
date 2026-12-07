//! Live provider smoke test — env-gated, skipped (not failed) without the
//! flag. Confirms endpoints, identifying User-Agent, and the `fiord-color`
//! style id (research.md residual gap) before release.
//!
//! Run: NCVIEW_TEST_LIVE_TILES=1 [NCVIEW_MAPTILER_KEY=...] cargo test --test tile_live

use image::GenericImageView;
use ncview_rs::render::tiles::TileTransport;
use ncview_rs::render::tiles::fetch::TileResponse;
use ncview_rs::render::tiles::preset::PresetId;

fn live_enabled() -> bool {
    std::env::var("NCVIEW_TEST_LIVE_TILES").is_ok_and(|v| v == "1")
}

/// Minimal live transport mirroring production reqwest setup.
struct LiveTransport {
    runtime: tokio::runtime::Runtime,
    client: reqwest::Client,
}

impl LiveTransport {
    fn new() -> Self {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let client = reqwest::Client::builder()
            .user_agent(format!(
                "ncview-rs/{} (+https://github.com/bbakernoaa/ncview-rs)",
                env!("CARGO_PKG_VERSION")
            ))
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .unwrap();
        Self { runtime, client }
    }
}

impl TileTransport for LiveTransport {
    fn fetch(&self, url: &str, _ua: &str) -> Result<Vec<u8>, String> {
        self.fetch_conditional(url, _ua, None)
            .map(|response| response.bytes)
    }

    fn fetch_conditional(
        &self,
        url: &str,
        _ua: &str,
        etag: Option<&str>,
    ) -> Result<TileResponse, String> {
        self.runtime.block_on(async {
            let mut request = self.client.get(url);
            if let Some(etag) = etag {
                request = request.header(reqwest::header::IF_NONE_MATCH, etag);
            }
            let response = request.send().await.map_err(|e| e.to_string())?;
            let status = response.status();
            if status == reqwest::StatusCode::NOT_MODIFIED {
                return Ok(TileResponse {
                    bytes: Vec::new(),
                    etag: etag.map(str::to_owned),
                    not_modified: true,
                });
            }
            if !status.is_success() {
                return Err(format!("HTTP {}", status.as_u16()));
            }
            let etag = response
                .headers()
                .get(reqwest::header::ETAG)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            let bytes = response.bytes().await.map_err(|e| e.to_string())?.to_vec();
            Ok(TileResponse {
                bytes,
                etag,
                not_modified: false,
            })
        })
    }
}

fn assert_png(bytes: &[u8]) {
    let image = image::load_from_memory(bytes).expect("provider must return a decodable image");
    assert_eq!(image.dimensions(), (256, 256));
}

#[test]
fn osm_and_positron_tiles_fetch_with_identifying_agent() {
    if !live_enabled() {
        eprintln!("skipped: set NCVIEW_TEST_LIVE_TILES=1");
        return;
    }
    let transport = LiveTransport::new();
    for preset in [PresetId::Osm, PresetId::Positron] {
        let url = preset.tile_url(2, 1, 1, None);
        let bytes = transport
            .fetch(&url, "")
            .unwrap_or_else(|e| panic!("{} fetch failed: {e}", preset.slug()));
        assert_png(&bytes);
    }
}

#[test]
fn maptiler_basic_and_fiord_style_ids_are_valid() {
    if !live_enabled() {
        eprintln!("skipped: set NCVIEW_TEST_LIVE_TILES=1");
        return;
    }
    let Ok(key) = std::env::var("NCVIEW_MAPTILER_KEY") else {
        eprintln!("skipped: NCVIEW_MAPTILER_KEY not set");
        return;
    };
    let transport = LiveTransport::new();
    for preset in [PresetId::MapTilerBasic, PresetId::MapTilerFiord] {
        let url = preset.tile_url(2, 1, 1, Some(&key));
        let bytes = transport
            .fetch(&url, "")
            .unwrap_or_else(|e| panic!("{} fetch failed (style id wrong?): {e}", preset.slug()));
        assert_png(&bytes);
    }
}

#[test]
fn conditional_request_returns_304_with_etag() {
    if !live_enabled() {
        eprintln!("skipped: set NCVIEW_TEST_LIVE_TILES=1");
        return;
    }
    let transport = LiveTransport::new();
    let url = PresetId::Osm.tile_url(2, 1, 1, None);
    let first: TileResponse = transport
        .fetch_conditional(&url, "", None)
        .expect("first fetch");
    if let Some(etag) = first.etag {
        let second = transport
            .fetch_conditional(&url, "", Some(&etag))
            .expect("conditional fetch");
        assert!(second.not_modified, "OSM must honor If-None-Match");
    }
}
