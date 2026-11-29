use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use crate::config::Config;
use crate::i18n;
use crate::ui::fonts;
use crate::ui::theme::{self, ThemeId};

static STEP: AtomicU32 = AtomicU32::new(5);
static WHEEL_ENABLED: AtomicBool = AtomicBool::new(true);
static AUTO_UPDATE: AtomicBool = AtomicBool::new(true);
static OSD_MS: AtomicU32 = AtomicU32::new(1500);
static CURRENT: Mutex<Option<Config>> = Mutex::new(None);

pub fn apply(cfg: &Config) {
    i18n::set(&cfg.language);
    theme::select(ThemeId::from_key(&cfg.theme));
    fonts::select(&cfg.font);
    STEP.store(cfg.step, Ordering::Relaxed);
    OSD_MS.store(cfg.osd_ms, Ordering::Relaxed);
    WHEEL_ENABLED.store(cfg.wheel_enabled, Ordering::Relaxed);
    AUTO_UPDATE.store(cfg.auto_update, Ordering::Relaxed);
    if let Ok(mut guard) = CURRENT.lock() {
        *guard = Some(cfg.clone());
    }
}

pub fn current() -> Config {
    CURRENT
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_default()
}

pub fn step() -> f32 {
    STEP.load(Ordering::Relaxed) as f32 / 100.0
}

pub fn wheel_enabled() -> bool {
    WHEEL_ENABLED.load(Ordering::Relaxed)
}

pub fn auto_update() -> bool {
    AUTO_UPDATE.load(Ordering::Relaxed)
}

pub fn osd_ms() -> u32 {
    OSD_MS.load(Ordering::Relaxed)
}
