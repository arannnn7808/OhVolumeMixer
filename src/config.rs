use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    pub language: String,
    pub theme: String,
    pub font: String,
    pub step: u32,
    pub osd_ms: u32,
    pub hotkey_up: String,
    pub hotkey_down: String,
    pub hotkey_mute: String,
    pub wheel_enabled: bool,
    pub auto_update: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: "auto".into(),
            theme: "system".into(),
            font: "inter".into(),
            step: 5,
            osd_ms: 1500,
            hotkey_up: "Ctrl+Alt+Up".into(),
            hotkey_down: "Ctrl+Alt+Down".into(),
            hotkey_mute: "Ctrl+Alt+M".into(),
            wheel_enabled: true,
            auto_update: true,
        }
    }
}

pub const STEP_RANGE: (u32, u32) = (1, 25);
pub const OSD_RANGE: (u32, u32) = (500, 5000);

impl Config {
    fn sanitize(mut self) -> Self {
        self.step = self.step.clamp(STEP_RANGE.0, STEP_RANGE.1);
        self.osd_ms = self.osd_ms.clamp(OSD_RANGE.0, OSD_RANGE.1);
        self
    }
}

const FILE_NAME: &str = "config.toml";
const APP_FOLDER: &str = "OhVolumeMixer";

fn portable_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
        .join(FILE_NAME)
}

fn user_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join(APP_FOLDER).join(FILE_NAME))
}

pub fn path() -> PathBuf {
    if cfg!(debug_assertions) {
        return portable_path();
    }
    user_path().unwrap_or_else(portable_path)
}

fn migrate(path: &PathBuf) {
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let legacy = portable_path();
    if !path.exists() && legacy.exists() && &legacy != path {
        let _ = std::fs::copy(&legacy, path);
    }
}

pub fn load() -> Result<Config, String> {
    let path = path();
    migrate(&path);
    if !path.exists() {
        let cfg = Config::default();
        save(&cfg);
        return Ok(cfg);
    }
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    toml::from_str::<Config>(&text)
        .map(Config::sanitize)
        .map_err(|e| e.to_string())
}

pub fn save(cfg: &Config) {
    if let Ok(text) = toml::to_string(cfg) {
        let _ = std::fs::write(path(), text);
    }
}
