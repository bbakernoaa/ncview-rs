//! Tile style preset catalog and credential resolution.
//!
//! Four compile-time presets (contracts/tile-presets.md). Key values are
//! never stored here; `{key}` substitution happens only at request
//! construction on the fetch worker, and constructed URLs are never logged.

/// Stable preset identifier, used in cache keys and session state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PresetId {
    Osm,
    Positron,
    MapTilerBasic,
    MapTilerFiord,
}

/// Whether a preset can be used right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    Available,
    NeedsKey,
}

impl PresetId {
    pub const ALL: [PresetId; 4] = [
        PresetId::Osm,
        PresetId::Positron,
        PresetId::MapTilerBasic,
        PresetId::MapTilerFiord,
    ];

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Osm => "OpenStreetMap",
            Self::Positron => "CARTO Positron",
            Self::MapTilerBasic => "MapTiler Basic",
            Self::MapTilerFiord => "MapTiler Fiord",
        }
    }

    /// Cache/session identifier (never contains credentials).
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Osm => "osm",
            Self::Positron => "positron",
            Self::MapTilerBasic => "maptiler-basic",
            Self::MapTilerFiord => "maptiler-fiord",
        }
    }

    pub const fn url_template(self) -> &'static str {
        match self {
            Self::Osm => "https://tile.openstreetmap.org/{z}/{x}/{y}.png",
            Self::Positron => "https://basemaps.cartocdn.com/light_all/{z}/{x}/{y}.png",
            Self::MapTilerBasic => {
                "https://api.maptiler.com/maps/basic-v2/256/{z}/{x}/{y}.png?key={key}"
            }
            Self::MapTilerFiord => {
                "https://api.maptiler.com/maps/fiord-color/256/{z}/{x}/{y}.png?key={key}"
            }
        }
    }

    pub const fn tile_size(self) -> u32 {
        256
    }

    pub const fn min_zoom(self) -> u8 {
        0
    }

    pub const fn max_zoom(self) -> u8 {
        match self {
            Self::Osm => 19,
            Self::Positron => 20,
            // Conservative clamp: MapTiler max zoom not verified first-party
            // (research.md R3); 14 covers regional science views.
            Self::MapTilerBasic | Self::MapTilerFiord => 14,
        }
    }

    pub const fn attribution(self) -> &'static str {
        match self {
            Self::Osm => "© OpenStreetMap contributors",
            Self::Positron => "© OpenStreetMap contributors © CARTO",
            Self::MapTilerBasic | Self::MapTilerFiord => "© MapTiler © OpenStreetMap contributors",
        }
    }

    /// Provider host for export provenance (never a full URL or key).
    pub const fn source_host(self) -> &'static str {
        match self {
            Self::Osm => "tile.openstreetmap.org",
            Self::Positron => "basemaps.cartocdn.com",
            Self::MapTilerBasic | Self::MapTilerFiord => "api.maptiler.com",
        }
    }

    pub const fn requires_key(self) -> bool {
        matches!(self, Self::MapTilerBasic | Self::MapTilerFiord)
    }

    pub const fn availability(self, key_present: bool) -> Availability {
        if self.requires_key() && !key_present {
            Availability::NeedsKey
        } else {
            Availability::Available
        }
    }

    /// Parse `NCVIEW_MAP_TILES` values. `off`, absent, or unknown ⇒ `None`.
    pub fn from_env_value(value: &str) -> Option<PresetId> {
        match value.trim().to_ascii_lowercase().as_str() {
            "osm" => Some(Self::Osm),
            "positron" => Some(Self::Positron),
            "maptiler-basic" => Some(Self::MapTilerBasic),
            "maptiler-fiord" => Some(Self::MapTilerFiord),
            _ => None,
        }
    }

    /// Build the request URL for a tile. Coordinates wrap/clamp before
    /// substitution. Returns an empty string when a required key is missing
    /// (no request may be attempted with a placeholder). The result contains
    /// the key and MUST NOT be logged, cached, or exported.
    pub fn tile_url(self, z: u8, x: u32, y: u32, key: Option<&str>) -> String {
        if self.requires_key() && key.is_none() {
            return String::new();
        }
        let coord = super::math::TileCoord::new(z, x, y);
        let url = self
            .url_template()
            .replace("{z}", &coord.z.to_string())
            .replace("{x}", &coord.x.to_string())
            .replace("{y}", &coord.y.to_string());
        match key {
            Some(key) if url.contains("{key}") => url.replace("{key}", key),
            Some(key) if matches!(self, Self::Positron) => format!("{url}?key={key}"),
            _ => url,
        }
    }
}
