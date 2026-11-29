//! Persisted preferences: `$XDG_CONFIG_HOME/kestrel/config.json` or
//! `~/.config/kestrel/config.json`. Saved on quit; command-line flags win.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::app::Tab;
use crate::table::{Col, Preset, ViewMode};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub interval_ms: u64,
    pub tab: Tab,
    pub preset: Preset,
    pub columns: Vec<Col>,
    pub sort: Option<Col>,
    pub desc: bool,
    pub mode: ViewMode,
    pub only_mine: bool,
    pub cpu_whole_machine: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            interval_ms: 1000,
            tab: Tab::Overview,
            preset: Preset::General,
            columns: Preset::General.columns().to_vec(),
            sort: None,
            desc: true,
            mode: ViewMode::Flat,
            only_mine: false,
            cpu_whole_machine: false,
        }
    }
}

pub fn path() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        Some(x) => PathBuf::from(x),
        None => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    };
    Some(base.join("kestrel").join("config.json"))
}

/// Load the config; any problem (missing, unreadable, corrupt) yields defaults.
pub fn load() -> Config {
    let Some(p) = path() else {
        return Config::default();
    };
    let Ok(text) = std::fs::read_to_string(&p) else {
        return Config::default();
    };
    let mut c: Config = serde_json::from_str(&text).unwrap_or_default();
    c.interval_ms = c.interval_ms.clamp(250, 10_000);
    if c.columns.is_empty() {
        c.columns = c.preset.columns().to_vec();
    }
    c
}

/// Save atomically (write a temp file, then rename). Errors are ignored:
/// failing to save preferences must never break the app.
pub fn save(c: &Config) {
    let Some(p) = path() else { return };
    let Some(dir) = p.parent() else { return };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let Ok(text) = serde_json::to_string_pretty(c) else {
        return;
    };
    let tmp = p.with_extension("json.tmp");
    if std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, &p).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_corrupt_input() {
        let c = Config {
            interval_ms: 2000,
            mode: ViewMode::Tree,
            ..Default::default()
        };
        let s = serde_json::to_string(&c).unwrap();
        let back: Config = serde_json::from_str(&s).unwrap();
        assert_eq!(c, back);
        // Unknown and missing fields are tolerated.
        let partial: Config = serde_json::from_str(r#"{"interval_ms": 500, "bogus": 1}"#).unwrap();
        assert_eq!(partial.interval_ms, 500);
        assert!(serde_json::from_str::<Config>("not json").is_err());
    }
}
