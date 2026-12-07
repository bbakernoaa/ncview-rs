//! Credential resolution for keyed presets.
//!
//! Keys come only from environment variables or the user config file, are
//! held in memory for URL construction, and are never logged or persisted.
//! Precedence per provider: environment variable > config file > absent.

use std::path::PathBuf;

use super::preset::PresetId;

/// A credential value that never prints plaintext. `Debug`/`Display` emit
/// `****`; the value is only reachable through [`SecretKey::expose`] at
/// request construction on the fetch worker.
#[derive(Clone)]
pub struct SecretKey(String);

impl SecretKey {
    pub fn new(value: String) -> Option<Self> {
        if value.is_empty() {
            None
        } else {
            Some(Self(value))
        }
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for SecretKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("****")
    }
}

impl std::fmt::Display for SecretKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("****")
    }
}

/// Resolve the key for a preset from the real environment and config file.
pub fn key_for(preset: PresetId) -> Option<SecretKey> {
    let env_name = match preset {
        PresetId::MapTilerBasic | PresetId::MapTilerFiord => "NCVIEW_MAPTILER_KEY",
        PresetId::Positron => "NCVIEW_CARTO_KEY",
        PresetId::Osm => return None,
    };
    let env_value = std::env::var(env_name).ok();
    let config = std::fs::read_to_string(config_path()).ok();
    resolve_from_sources(preset, env_value, config.as_deref())
}

/// Deterministic resolver for tests: env value wins over config JSON.
/// Malformed config is ignored (never fatal), mirroring `.ncmap` tolerance.
pub fn resolve_from_sources(
    preset: PresetId,
    env_value: Option<String>,
    config_json: Option<&str>,
) -> Option<SecretKey> {
    let field = match preset {
        PresetId::MapTilerBasic | PresetId::MapTilerFiord => "maptiler_key",
        PresetId::Positron => "carto_key",
        PresetId::Osm => return None,
    };
    if let Some(key) = env_value.and_then(SecretKey::new) {
        return Some(key);
    }
    let json = config_json?;
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    SecretKey::new(value.get(field)?.as_str()?.to_owned())
}

fn config_path() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(dir).join("ncview").join("config.json");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".config")
            .join("ncview")
            .join("config.json");
    }
    PathBuf::from("ncview-config.json")
}
