//! Preset catalog contract (contracts/tile-presets.md).

use ncview_rs::render::tiles::preset::{Availability, PresetId};

#[test]
fn catalog_has_exactly_four_presets_with_exact_templates() {
    let all = PresetId::ALL;
    assert_eq!(all.len(), 4);
    assert_eq!(
        PresetId::Osm.url_template(),
        "https://tile.openstreetmap.org/{z}/{x}/{y}.png"
    );
    assert_eq!(
        PresetId::Positron.url_template(),
        "https://basemaps.cartocdn.com/light_all/{z}/{x}/{y}.png"
    );
    assert_eq!(
        PresetId::MapTilerBasic.url_template(),
        "https://api.maptiler.com/maps/basic-v2/256/{z}/{x}/{y}.png?key={key}"
    );
    assert_eq!(
        PresetId::MapTilerFiord.url_template(),
        "https://api.maptiler.com/maps/fiord-color/256/{z}/{x}/{y}.png?key={key}"
    );
}

#[test]
fn zoom_ranges_and_tile_size_match_contract() {
    assert_eq!(
        (PresetId::Osm.min_zoom(), PresetId::Osm.max_zoom()),
        (0, 19)
    );
    assert_eq!(
        (PresetId::Positron.min_zoom(), PresetId::Positron.max_zoom()),
        (0, 20)
    );
    for preset in [PresetId::MapTilerBasic, PresetId::MapTilerFiord] {
        assert_eq!((preset.min_zoom(), preset.max_zoom()), (0, 14));
    }
    for preset in PresetId::ALL {
        assert_eq!(preset.tile_size(), 256);
    }
}

#[test]
fn attribution_strings_are_exact() {
    assert_eq!(PresetId::Osm.attribution(), "© OpenStreetMap contributors");
    assert_eq!(
        PresetId::Positron.attribution(),
        "© OpenStreetMap contributors © CARTO"
    );
    for preset in [PresetId::MapTilerBasic, PresetId::MapTilerFiord] {
        assert_eq!(
            preset.attribution(),
            "© MapTiler © OpenStreetMap contributors"
        );
    }
}

#[test]
fn availability_matrix_gates_maptiler_on_key() {
    assert_eq!(PresetId::Osm.availability(false), Availability::Available);
    assert_eq!(
        PresetId::Positron.availability(false),
        Availability::Available
    );
    assert_eq!(
        PresetId::MapTilerBasic.availability(false),
        Availability::NeedsKey
    );
    assert_eq!(
        PresetId::MapTilerFiord.availability(false),
        Availability::NeedsKey
    );
    for preset in PresetId::ALL {
        assert_eq!(preset.availability(true), Availability::Available);
    }
    assert!(!PresetId::Osm.requires_key());
    assert!(!PresetId::Positron.requires_key());
    assert!(PresetId::MapTilerBasic.requires_key());
    assert!(PresetId::MapTilerFiord.requires_key());
}

#[test]
fn url_substitution_uses_wrapped_coordinates_and_redacts_key() {
    let url = PresetId::Osm.tile_url(4, 9, 12, None);
    assert_eq!(url, "https://tile.openstreetmap.org/4/9/12.png");
    // x wraps modulo 2^z before substitution.
    let url = PresetId::Osm.tile_url(2, 4, 1, None);
    assert_eq!(url, "https://tile.openstreetmap.org/2/0/1.png");
    // MapTiler without key must not produce a request URL.
    assert!(PresetId::MapTilerBasic.tile_url(1, 0, 0, None).is_empty());
    let url = PresetId::MapTilerBasic.tile_url(1, 0, 0, Some("SECRET"));
    assert_eq!(
        url,
        "https://api.maptiler.com/maps/basic-v2/256/1/0/0.png?key=SECRET"
    );
    // Positron carries the optional key only when supplied.
    assert_eq!(
        PresetId::Positron.tile_url(1, 0, 0, None),
        "https://basemaps.cartocdn.com/light_all/1/0/0.png"
    );
    assert_eq!(
        PresetId::Positron.tile_url(1, 0, 0, Some("CK")),
        "https://basemaps.cartocdn.com/light_all/1/0/0.png?key=CK"
    );
}

#[test]
fn env_preset_names_parse_and_invalid_falls_back_off() {
    assert_eq!(PresetId::from_env_value("osm"), Some(PresetId::Osm));
    assert_eq!(
        PresetId::from_env_value("maptiler-basic"),
        Some(PresetId::MapTilerBasic)
    );
    assert_eq!(
        PresetId::from_env_value("maptiler-fiord"),
        Some(PresetId::MapTilerFiord)
    );
    assert_eq!(
        PresetId::from_env_value("positron"),
        Some(PresetId::Positron)
    );
    assert_eq!(PresetId::from_env_value("off"), None);
    assert_eq!(PresetId::from_env_value("bogus"), None);
}

#[test]
fn no_preset_constant_contains_a_real_key() {
    for preset in PresetId::ALL {
        let template = preset.url_template();
        if template.contains("{key}") {
            assert!(template.ends_with("?key={key}"));
        } else {
            assert!(!template.contains("key="));
        }
    }
}
