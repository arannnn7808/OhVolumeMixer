use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Globalization::GetUserDefaultUILanguage;

mod ca;
mod cs;
mod de;
mod en;
mod es;
mod fr;
mod hi;
mod id;
mod it;
mod ja;
mod ko;
mod nl;
mod pl;
mod pt;
mod ru;
mod sv;
mod tr;
mod uk;
mod vi;
mod zh_cn;
mod zh_tw;

pub const AUTO: &str = "auto";

pub struct Text {
    pub name: &'static str,
    pub settings: &'static str,
    pub start_with_windows: &'static str,
    pub auto_update: &'static str,
    pub auto_update_hint: &'static str,
    pub updating: &'static str,
    pub exit: &'static str,
    pub muted: &'static str,
    pub no_audio: &'static str,
    pub not_found: &'static str,
    pub not_found_hint: &'static str,
    pub multiple_windows: &'static str,
    pub multiple_windows_hint: &'static str,
    pub general: &'static str,
    pub shortcuts: &'static str,
    pub appearance: &'static str,
    pub language: &'static str,
    pub system_language: &'static str,
    pub volume_step: &'static str,
    pub volume_step_hint: &'static str,
    pub osd_duration: &'static str,
    pub osd_duration_hint: &'static str,
    pub volume_up: &'static str,
    pub volume_down: &'static str,
    pub mute: &'static str,
    pub wheel: &'static str,
    pub wheel_hint: &'static str,
    pub press_keys: &'static str,
    pub capture_hint: &'static str,
    pub not_set: &'static str,
    pub in_use: &'static str,
    pub theme: &'static str,
    pub font: &'static str,
    pub themes: [&'static str; 20],
    pub startup_failed: &'static str,
    pub config_invalid: &'static str,
}

pub struct Language {
    pub code: &'static str,
    pub text: &'static Text,
    primary: u16,
    traditional: bool,
    pub faces: &'static [&'static str],
}

const fn lang(code: &'static str, text: &'static Text, primary: u16) -> Language {
    Language {
        code,
        text,
        primary,
        traditional: false,
        faces: &[],
    }
}

pub const LANGUAGES: [Language; 21] = [
    lang("en", &en::TEXT, 0x09),
    lang("es", &es::TEXT, 0x0A),
    lang("ca", &ca::TEXT, 0x03),
    lang("pt", &pt::TEXT, 0x16),
    lang("fr", &fr::TEXT, 0x0C),
    lang("de", &de::TEXT, 0x07),
    lang("it", &it::TEXT, 0x10),
    lang("nl", &nl::TEXT, 0x13),
    lang("pl", &pl::TEXT, 0x15),
    lang("cs", &cs::TEXT, 0x05),
    lang("sv", &sv::TEXT, 0x1D),
    lang("ru", &ru::TEXT, 0x19),
    lang("uk", &uk::TEXT, 0x22),
    lang("tr", &tr::TEXT, 0x1F),
    lang("id", &id::TEXT, 0x21),
    lang("vi", &vi::TEXT, 0x2A),
    Language {
        faces: &["Nirmala UI"],
        ..lang("hi", &hi::TEXT, 0x39)
    },
    Language {
        faces: &["Yu Gothic UI", "Meiryo UI"],
        ..lang("ja", &ja::TEXT, 0x11)
    },
    Language {
        faces: &["Malgun Gothic"],
        ..lang("ko", &ko::TEXT, 0x12)
    },
    Language {
        faces: &["Microsoft YaHei UI"],
        ..lang("zh-CN", &zh_cn::TEXT, 0x04)
    },
    Language {
        faces: &["Microsoft JhengHei UI"],
        traditional: true,
        ..lang("zh-TW", &zh_tw::TEXT, 0x04)
    },
];

static CURRENT: AtomicUsize = AtomicUsize::new(0);

pub fn current() -> &'static Language {
    &LANGUAGES[CURRENT.load(Ordering::Relaxed)]
}

pub fn current_index() -> usize {
    CURRENT.load(Ordering::Relaxed)
}

pub fn text() -> &'static Text {
    current().text
}

pub fn index_of(code: &str) -> Option<usize> {
    LANGUAGES
        .iter()
        .position(|l| l.code.eq_ignore_ascii_case(code))
}

pub fn set(code: &str) {
    let index = index_of(code).unwrap_or_else(detect);
    CURRENT.store(index, Ordering::Relaxed);
}

fn detect() -> usize {
    let id = unsafe { GetUserDefaultUILanguage() };
    let primary = id & 0x3FF;
    let traditional = matches!(id, 0x0404 | 0x0C04 | 0x1404);
    LANGUAGES
        .iter()
        .position(|l| l.primary == primary && (primary != 0x04 || l.traditional == traditional))
        .unwrap_or(0)
}
