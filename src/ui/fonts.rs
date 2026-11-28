use std::sync::atomic::{AtomicUsize, Ordering};

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Graphics::Gdi::{
    AddFontMemResourceEx, CreateFontW, DeleteObject, GetGlyphIndicesW, GetTextFaceW, SelectObject,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, GGI_MARK_NONEXISTING_GLYPHS, HDC,
    HFONT, OUT_DEFAULT_PRECIS,
};

use crate::i18n;

#[derive(Clone, Copy)]
pub enum Role {
    Text,
    Display,
    Glyph,
    Neutral,
}

pub struct FontChoice {
    pub key: &'static str,
    pub label: &'static str,
    family: Option<&'static str>,
    data: &'static [&'static [u8]],
}

pub const CHOICES: [FontChoice; 6] = [
    FontChoice {
        key: "inter",
        label: "Inter",
        family: Some("Inter"),
        data: &[
            include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
            include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
        ],
    },
    FontChoice {
        key: "segoe",
        label: "Segoe UI",
        family: None,
        data: &[],
    },
    FontChoice {
        key: "manrope",
        label: "Manrope",
        family: Some("Manrope"),
        data: &[
            include_bytes!("../../assets/fonts/Manrope-Regular.ttf"),
            include_bytes!("../../assets/fonts/Manrope-SemiBold.ttf"),
        ],
    },
    FontChoice {
        key: "nunito",
        label: "Nunito",
        family: Some("Nunito"),
        data: &[
            include_bytes!("../../assets/fonts/Nunito-Regular.ttf"),
            include_bytes!("../../assets/fonts/Nunito-SemiBold.ttf"),
        ],
    },
    FontChoice {
        key: "jakarta",
        label: "Plus Jakarta Sans",
        family: Some("Plus Jakarta Sans"),
        data: &[
            include_bytes!("../../assets/fonts/PlusJakartaSans-Regular.ttf"),
            include_bytes!("../../assets/fonts/PlusJakartaSans-SemiBold.ttf"),
        ],
    },
    FontChoice {
        key: "outfit",
        label: "Outfit",
        family: Some("Outfit"),
        data: &[
            include_bytes!("../../assets/fonts/Outfit-Regular.ttf"),
            include_bytes!("../../assets/fonts/Outfit-SemiBold.ttf"),
        ],
    },
];

const TEXT_FACES: [&str; 2] = ["Segoe UI Variable Text", "Segoe UI"];
const DISPLAY_FACES: [&str; 2] = ["Segoe UI Variable Display", "Segoe UI"];
const GLYPH_FACES: [&str; 2] = ["Segoe Fluent Icons", "Segoe MDL2 Assets"];
const NEUTRAL_FACES: [&str; 1] = ["Segoe UI"];
const SEMIBOLD: i32 = 600;
const MISSING_GLYPH: u16 = 0xFFFF;

static SELECTED: AtomicUsize = AtomicUsize::new(0);

pub fn load_embedded() {
    for choice in &CHOICES {
        for data in choice.data {
            let count = 0u32;
            unsafe {
                AddFontMemResourceEx(data.as_ptr().cast(), data.len() as u32, None, &count);
            }
        }
    }
}

pub fn index_of(key: &str) -> Option<usize> {
    CHOICES
        .iter()
        .position(|c| c.key.eq_ignore_ascii_case(key.trim()))
}

pub fn select(key: &str) {
    SELECTED.store(index_of(key).unwrap_or(0), Ordering::Relaxed);
}

pub fn selected_index() -> usize {
    SELECTED.load(Ordering::Relaxed)
}

fn face_of(dc: HDC, font: HFONT) -> String {
    let mut buf = [0u16; 64];
    unsafe {
        let previous = SelectObject(dc, font.into());
        let len = GetTextFaceW(dc, Some(&mut buf));
        SelectObject(dc, previous);
        String::from_utf16_lossy(&buf[..(len.max(1) as usize - 1)])
    }
}

fn covers(dc: HDC, font: HFONT, sample: &[u16]) -> bool {
    if sample.is_empty() {
        return true;
    }
    let mut glyphs = vec![0u16; sample.len()];
    unsafe {
        let previous = SelectObject(dc, font.into());
        let converted = GetGlyphIndicesW(
            dc,
            PCWSTR(sample.as_ptr()),
            sample.len() as i32,
            glyphs.as_mut_ptr(),
            GGI_MARK_NONEXISTING_GLYPHS,
        );
        SelectObject(dc, previous);
        converted as usize == sample.len() && glyphs.iter().all(|&g| g != MISSING_GLYPH)
    }
}

fn language_sample() -> Vec<u16> {
    let t = i18n::text();
    [
        t.name,
        t.general,
        t.shortcuts,
        t.appearance,
        t.volume_step_hint,
        t.wheel_hint,
        t.not_found_hint,
        t.muted,
    ]
    .concat()
    .chars()
    .filter(|c| c.is_alphabetic())
    .collect::<String>()
    .encode_utf16()
    .collect()
}

fn make(face: &str, height: i32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            &HSTRING::from(face),
        )
    }
}

fn family_faces(family: &str, weight: i32) -> Vec<String> {
    if weight >= SEMIBOLD {
        vec![format!("{family} SemiBold"), family.to_string()]
    } else {
        vec![family.to_string()]
    }
}

pub fn create(dc: HDC, role: Role, height: i32, weight: i32) -> HFONT {
    let mut candidates: Vec<(String, bool)> = Vec::new();
    match role {
        Role::Glyph => candidates.extend(GLYPH_FACES.iter().map(|f| (f.to_string(), false))),
        Role::Neutral => candidates.extend(NEUTRAL_FACES.iter().map(|f| (f.to_string(), false))),
        Role::Text | Role::Display => {
            candidates.extend(i18n::current().faces.iter().map(|f| (f.to_string(), false)));
            if let Some(family) = CHOICES[selected_index()].family {
                candidates.extend(family_faces(family, weight).into_iter().map(|f| (f, true)));
            }
            let base: &[&str] = if matches!(role, Role::Text) {
                &TEXT_FACES
            } else {
                &DISPLAY_FACES
            };
            candidates.extend(base.iter().map(|f| (f.to_string(), false)));
        }
    }

    let sample = language_sample();
    let (last, rest) = candidates.split_last().expect("font candidates");
    for (face, check) in rest {
        let font = make(face, height, weight);
        let found = face_of(dc, font).eq_ignore_ascii_case(face);
        if found && (!check || covers(dc, font, &sample)) {
            return font;
        }
        unsafe {
            let _ = DeleteObject(font.into());
        }
    }
    make(&last.0, height, weight)
}

pub fn sample(dc: HDC, index: usize, height: i32) -> HFONT {
    match CHOICES[index].family {
        Some(family) => make(family, height, 400),
        None => {
            let font = make(TEXT_FACES[0], height, 400);
            if face_of(dc, font).eq_ignore_ascii_case(TEXT_FACES[0]) {
                return font;
            }
            unsafe {
                let _ = DeleteObject(font.into());
            }
            make(TEXT_FACES[1], height, 400)
        }
    }
}

pub fn delete(fonts: &[HFONT]) {
    for font in fonts {
        unsafe {
            let _ = DeleteObject((*font).into());
        }
    }
}
