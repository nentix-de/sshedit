//! Settings in the system's configuration folder (`dirs::config_dir()`).

use crate::t;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub workdir: Option<PathBuf>,
    /// "system", "light" or "dark"
    pub theme: String,
    /// Code of a file in `locales/`, e.g. "en" or "de"
    pub language: String,
    pub window_size: Option<[f32; 2]>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            workdir: None,
            theme: "system".into(),
            language: crate::i18n::DEFAULT.into(),
            window_size: None,
        }
    }
}

pub fn settings_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("sshedit").join("settings.json"))
}

impl Settings {
    pub fn load() -> Settings {
        // Early builds used a folder named "nentix-sshedit"; keep reading those settings.
        let old = dirs::config_dir().map(|d| d.join("nentix-sshedit").join("settings.json"));
        [settings_path(), old]
            .into_iter()
            .flatten()
            .find_map(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let p = settings_path().ok_or(t!("settings.no_config_dir"))?;
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(p, json).map_err(|e| e.to_string())
    }
}
