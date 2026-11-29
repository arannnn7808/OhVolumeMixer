use std::sync::atomic::{AtomicUsize, Ordering};

use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{
    RegGetValueW, HKEY_CURRENT_USER, REG_VALUE_TYPE, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD,
};

use super::canvas::{mix, Rgb};

const PERSONALIZE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
const ACCENT: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeId {
    System,
    Dark,
    Light,
    Midnight,
    Ocean,
    Forest,
    Sunset,
    Rose,
    Graphite,
    Sand,
    Lavender,
    Mint,
    Sky,
    Peach,
    Nebula,
    Cherry,
    Mocha,
    Neon,
    Amber,
    Slate,
}

pub const ALL: [ThemeId; 20] = [
    ThemeId::System,
    ThemeId::Dark,
    ThemeId::Light,
    ThemeId::Midnight,
    ThemeId::Ocean,
    ThemeId::Forest,
    ThemeId::Sunset,
    ThemeId::Rose,
    ThemeId::Graphite,
    ThemeId::Sand,
    ThemeId::Lavender,
    ThemeId::Mint,
    ThemeId::Sky,
    ThemeId::Peach,
    ThemeId::Nebula,
    ThemeId::Cherry,
    ThemeId::Mocha,
    ThemeId::Neon,
    ThemeId::Amber,
    ThemeId::Slate,
];

const KEYS: [&str; 20] = [
    "system", "dark", "light", "midnight", "ocean", "forest", "sunset", "rose", "graphite", "sand",
    "lavender", "mint", "sky", "peach", "nebula", "cherry", "mocha", "neon", "amber", "slate",
];

impl ThemeId {
    pub fn index(self) -> usize {
        ALL.iter().position(|t| *t == self).unwrap_or(0)
    }

    pub fn key(self) -> &'static str {
        KEYS[self.index()]
    }

    pub fn from_key(key: &str) -> Self {
        KEYS.iter()
            .position(|k| k.eq_ignore_ascii_case(key.trim()))
            .map(|i| ALL[i])
            .unwrap_or(ThemeId::System)
    }
}

static SELECTED: AtomicUsize = AtomicUsize::new(0);

pub fn select(id: ThemeId) {
    SELECTED.store(id.index(), Ordering::Relaxed);
}

pub fn selected() -> ThemeId {
    ALL[SELECTED.load(Ordering::Relaxed)]
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub light: bool,
    pub window: Rgb,
    pub row: Rgb,
    pub row_hover: Rgb,
    pub control: Rgb,
    pub control_hover: Rgb,
    pub card_top: Rgb,
    pub card_bottom: Rgb,
    pub border: Rgb,
    pub border_strength: f32,
    pub track: Rgb,
    pub accent: Rgb,
    pub accent_soft: Rgb,
    pub on_accent: Rgb,
    pub muted: Rgb,
    pub thumb: Rgb,
    pub text: Rgb,
    pub text_dim: Rgb,
    pub danger: Rgb,
    pub shadow: f32,
}

struct Palette {
    light: bool,
    background: Rgb,
    surface: Rgb,
    text: Rgb,
    accent: Rgb,
}

const fn palette(light: bool, background: Rgb, surface: Rgb, text: Rgb, accent: Rgb) -> Palette {
    Palette {
        light,
        background,
        surface,
        text,
        accent,
    }
}

const DARK: Palette = palette(
    false,
    [32.0, 32.0, 32.0],
    [43.0, 43.0, 43.0],
    [255.0, 255.0, 255.0],
    [96.0, 205.0, 255.0],
);
const LIGHT: Palette = palette(
    true,
    [243.0, 243.0, 243.0],
    [251.0, 251.0, 251.0],
    [26.0, 26.0, 26.0],
    [0.0, 95.0, 184.0],
);
const MIDNIGHT: Palette = palette(
    false,
    [14.0, 18.0, 32.0],
    [26.0, 32.0, 52.0],
    [232.0, 236.0, 248.0],
    [124.0, 160.0, 255.0],
);
const OCEAN: Palette = palette(
    false,
    [8.0, 30.0, 40.0],
    [15.0, 48.0, 62.0],
    [226.0, 246.0, 250.0],
    [56.0, 214.0, 200.0],
);
const FOREST: Palette = palette(
    false,
    [17.0, 27.0, 21.0],
    [29.0, 45.0, 35.0],
    [228.0, 240.0, 230.0],
    [126.0, 206.0, 118.0],
);
const SUNSET: Palette = palette(
    false,
    [34.0, 19.0, 26.0],
    [56.0, 31.0, 40.0],
    [252.0, 236.0, 232.0],
    [255.0, 140.0, 92.0],
);
const ROSE: Palette = palette(
    true,
    [251.0, 239.0, 243.0],
    [255.0, 249.0, 251.0],
    [64.0, 30.0, 42.0],
    [222.0, 64.0, 124.0],
);
const GRAPHITE: Palette = palette(
    false,
    [18.0, 18.0, 18.0],
    [32.0, 32.0, 32.0],
    [236.0, 236.0, 236.0],
    [200.0, 200.0, 208.0],
);
const SAND: Palette = palette(
    true,
    [242.0, 235.0, 222.0],
    [250.0, 246.0, 238.0],
    [58.0, 46.0, 34.0],
    [190.0, 120.0, 48.0],
);

const LAVENDER: Palette = palette(
    true,
    [244.0, 240.0, 252.0],
    [253.0, 251.0, 255.0],
    [44.0, 34.0, 66.0],
    [124.0, 88.0, 220.0],
);
const MINT: Palette = palette(
    true,
    [236.0, 247.0, 242.0],
    [249.0, 255.0, 252.0],
    [26.0, 52.0, 42.0],
    [18.0, 156.0, 116.0],
);
const SKY: Palette = palette(
    true,
    [236.0, 244.0, 252.0],
    [249.0, 252.0, 255.0],
    [22.0, 40.0, 62.0],
    [28.0, 132.0, 226.0],
);
const PEACH: Palette = palette(
    true,
    [253.0, 240.0, 232.0],
    [255.0, 250.0, 246.0],
    [72.0, 40.0, 28.0],
    [236.0, 104.0, 64.0],
);
const NEBULA: Palette = palette(
    false,
    [21.0, 15.0, 36.0],
    [36.0, 26.0, 58.0],
    [238.0, 232.0, 252.0],
    [182.0, 124.0, 255.0],
);
const CHERRY: Palette = palette(
    false,
    [28.0, 11.0, 15.0],
    [48.0, 19.0, 25.0],
    [252.0, 232.0, 234.0],
    [255.0, 84.0, 104.0],
);
const MOCHA: Palette = palette(
    false,
    [29.0, 23.0, 19.0],
    [46.0, 37.0, 31.0],
    [242.0, 230.0, 218.0],
    [214.0, 162.0, 106.0],
);
const NEON: Palette = palette(
    false,
    [11.0, 9.0, 22.0],
    [23.0, 19.0, 40.0],
    [234.0, 240.0, 255.0],
    [0.0, 230.0, 255.0],
);
const AMBER: Palette = palette(
    false,
    [23.0, 19.0, 11.0],
    [39.0, 33.0, 20.0],
    [250.0, 240.0, 220.0],
    [255.0, 190.0, 30.0],
);
const SLATE: Palette = palette(
    false,
    [23.0, 27.0, 33.0],
    [35.0, 41.0, 50.0],
    [226.0, 232.0, 240.0],
    [100.0, 178.0, 236.0],
);

fn luminance(c: Rgb) -> f32 {
    (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) / 255.0
}

fn build(p: &Palette) -> Theme {
    let ink = if p.light {
        [0.0, 0.0, 0.0]
    } else {
        [255.0, 255.0, 255.0]
    };
    Theme {
        light: p.light,
        window: p.background,
        row: p.surface,
        row_hover: mix(p.surface, ink, 0.035),
        control: mix(p.surface, ink, if p.light { 0.04 } else { 0.06 }),
        control_hover: mix(p.surface, ink, if p.light { 0.08 } else { 0.11 }),
        card_top: mix(p.surface, ink, if p.light { 0.0 } else { 0.03 }),
        card_bottom: mix(p.surface, p.background, 0.5),
        border: ink,
        border_strength: if p.light { 0.10 } else { 0.09 },
        track: mix(p.surface, p.text, 0.28),
        accent: p.accent,
        accent_soft: mix(p.accent, p.surface, 0.35),
        on_accent: if luminance(p.accent) > 0.55 {
            [16.0, 16.0, 16.0]
        } else {
            [255.0, 255.0, 255.0]
        },
        muted: mix(p.surface, p.text, 0.45),
        thumb: if p.light {
            [255.0, 255.0, 255.0]
        } else {
            mix(p.surface, p.text, 0.16)
        },
        text: p.text,
        text_dim: mix(p.text, p.surface, if p.light { 0.38 } else { 0.30 }),
        danger: if p.light {
            [196.0, 43.0, 28.0]
        } else {
            [255.0, 120.0, 110.0]
        },
        shadow: if p.light { 0.20 } else { 0.42 },
    }
}

fn reg_dword(key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = 4u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut _ as *mut _),
            Some(&mut size),
        )
        .ok()
        .ok()?;
    }
    Some(data)
}

fn accent_palette() -> Option<[u8; 32]> {
    let mut data = [0u8; 32];
    let mut size = data.len() as u32;
    let mut kind = REG_VALUE_TYPE(0);
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            ACCENT,
            w!("AccentPalette"),
            RRF_RT_REG_BINARY,
            Some(&mut kind),
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()
        .ok()?;
    }
    (size >= 32).then_some(data)
}

fn palette_color(palette: &[u8; 32], index: usize) -> Rgb {
    let i = index * 4;
    [
        palette[i] as f32,
        palette[i + 1] as f32,
        palette[i + 2] as f32,
    ]
}

fn system() -> Theme {
    let light = reg_dword(PERSONALIZE, w!("SystemUsesLightTheme")) == Some(1);
    let mut theme = build(if light { &LIGHT } else { &DARK });
    if let Some(palette) = accent_palette() {
        let (main, soft) = if light { (4, 3) } else { (1, 2) };
        theme.accent = palette_color(&palette, main);
        theme.accent_soft = palette_color(&palette, soft);
        theme.on_accent = if luminance(theme.accent) > 0.55 {
            [16.0, 16.0, 16.0]
        } else {
            [255.0, 255.0, 255.0]
        };
    }
    theme
}

pub fn resolve(id: ThemeId) -> Theme {
    match id {
        ThemeId::System => system(),
        ThemeId::Dark => build(&DARK),
        ThemeId::Light => build(&LIGHT),
        ThemeId::Midnight => build(&MIDNIGHT),
        ThemeId::Ocean => build(&OCEAN),
        ThemeId::Forest => build(&FOREST),
        ThemeId::Sunset => build(&SUNSET),
        ThemeId::Rose => build(&ROSE),
        ThemeId::Graphite => build(&GRAPHITE),
        ThemeId::Sand => build(&SAND),
        ThemeId::Lavender => build(&LAVENDER),
        ThemeId::Mint => build(&MINT),
        ThemeId::Sky => build(&SKY),
        ThemeId::Peach => build(&PEACH),
        ThemeId::Nebula => build(&NEBULA),
        ThemeId::Cherry => build(&CHERRY),
        ThemeId::Mocha => build(&MOCHA),
        ThemeId::Neon => build(&NEON),
        ThemeId::Amber => build(&AMBER),
        ThemeId::Slate => build(&SLATE),
    }
}

pub fn current() -> Theme {
    resolve(selected())
}
