//! Credential contract: env > config precedence, redaction everywhere,
//! malformed config tolerance (contracts/environment.md, FR-008).

use ncview_rs::render::tiles::credentials::{SecretKey, resolve_from_sources};
use ncview_rs::render::tiles::preset::PresetId;

#[test]
fn env_overrides_config_file_deterministically() {
    let key = resolve_from_sources(
        PresetId::MapTilerBasic,
        Some("ENVKEY".to_owned()),
        Some(r#"{"maptiler_key":"CONFIGKEY"}"#),
    );
    assert_eq!(
        key.map(|k| k.expose().to_owned()),
        Some("ENVKEY".to_owned())
    );
    let key = resolve_from_sources(
        PresetId::MapTilerBasic,
        None,
        Some(r#"{"maptiler_key":"CONFIGKEY"}"#),
    );
    assert_eq!(
        key.map(|k| k.expose().to_owned()),
        Some("CONFIGKEY".to_owned())
    );
}

#[test]
fn carto_key_resolves_from_both_sources() {
    let key = resolve_from_sources(
        PresetId::Positron,
        Some("CARTOENV".to_owned()),
        Some(r#"{"carto_key":"CARTOCONFIG"}"#),
    );
    assert_eq!(
        key.map(|k| k.expose().to_owned()),
        Some("CARTOENV".to_owned())
    );
    let key = resolve_from_sources(PresetId::Positron, None, Some(r#"{"carto_key":"CC"}"#));
    assert_eq!(key.map(|k| k.expose().to_owned()), Some("CC".to_owned()));
    // OSM never takes a key.
    assert!(resolve_from_sources(PresetId::Osm, Some("X".to_owned()), Some("{}")).is_none());
}

#[test]
fn malformed_config_is_ignored_not_fatal() {
    assert!(resolve_from_sources(PresetId::MapTilerBasic, None, Some("{not json")).is_none());
    assert!(resolve_from_sources(PresetId::MapTilerBasic, None, Some("")).is_none());
    assert!(
        resolve_from_sources(
            PresetId::MapTilerBasic,
            None,
            Some(r#"{"maptiler_key":42}"#)
        )
        .is_none()
    );
    assert!(resolve_from_sources(PresetId::MapTilerFiord, None, None).is_none());
}

#[test]
fn empty_values_are_absent() {
    assert!(resolve_from_sources(PresetId::MapTilerBasic, Some(String::new()), None).is_none());
    assert!(
        resolve_from_sources(
            PresetId::MapTilerBasic,
            None,
            Some(r#"{"maptiler_key":""}"#)
        )
        .is_none()
    );
}

#[test]
fn secret_key_never_prints_plaintext() {
    let key = SecretKey::new("SUPERSECRET".to_owned()).unwrap();
    assert_eq!(format!("{key:?}"), "****");
    assert_eq!(format!("{key}"), "****");
    assert!(!format!("{key:?}").contains("SUPERSECRET"));
    assert_eq!(key.expose(), "SUPERSECRET");
    assert!(SecretKey::new(String::new()).is_none());
}

#[test]
fn fetch_request_debug_redacts_the_key() {
    use ncview_rs::render::tiles::fetch::FetchRequest;
    use ncview_rs::render::tiles::math::TileCoord;
    let request = FetchRequest {
        generation: 1,
        preset: PresetId::MapTilerBasic,
        coords: vec![TileCoord::new(1, 0, 0)],
        key: SecretKey::new("SUPERSECRET".to_owned()),
    };
    let printed = format!("{request:?}");
    assert!(!printed.contains("SUPERSECRET"), "key leaked: {printed}");
    assert!(printed.contains("****"));
}
