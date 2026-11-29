#![allow(clippy::too_many_arguments)]

use windows::Win32::Graphics::Gdi::{DT_CENTER, DT_LEFT, DT_RIGHT};

use super::view::UiFonts;
use crate::ui::canvas::{mix, RectF, Rgb};
use crate::ui::painter::Painter;
use crate::ui::theme::Theme;

pub const ROW_TEXT_INSET: f32 = 54.0;
pub const ROW_HINT_TOP: f32 = 33.0;
pub const ROW_HINT_BOTTOM: f32 = 12.0;
const THEME_LABEL_HEIGHT: f32 = 22.0;
pub const GLYPH_CHEVRON: char = '\u{E70D}';
pub const GLYPH_CHECK: char = '\u{E73E}';

pub struct Field<'a> {
    pub text: &'a str,
    pub dim: bool,
    pub glyph: Option<char>,
    pub latin: bool,
    pub hover: bool,
    pub focus: bool,
    pub error: bool,
}

pub fn row(
    p: &mut Painter,
    theme: &Theme,
    fonts: &UiFonts,
    rect: RectF,
    glyph: char,
    title: &str,
    hint: Option<(&str, Rgb)>,
    title_right: f32,
    hover: bool,
    s: f32,
) {
    let radius = 7.0 * s;
    let fill = if hover { theme.row_hover } else { theme.row };
    p.rect(rect, radius, fill, 1.0);
    p.stroke(rect, radius, s, theme.border, theme.border_strength * 0.7);

    let cy = (rect.top + rect.bottom) * 0.5;
    let glyph_rect = RectF::new(rect.left + 16.0 * s, cy - 12.0 * s, 24.0 * s, 24.0 * s);
    p.text(
        &glyph.to_string(),
        glyph_rect,
        fonts.glyph,
        theme.text,
        DT_CENTER,
    );

    let left = rect.left + ROW_TEXT_INSET * s;
    match hint {
        Some((hint, color)) => {
            let title_rect = RectF {
                left,
                top: rect.top + 11.0 * s,
                right: title_right,
                bottom: rect.top + ROW_HINT_TOP * s,
            };
            let hint_rect = RectF {
                left,
                top: rect.top + ROW_HINT_TOP * s,
                right: title_right,
                bottom: rect.bottom,
            };
            p.text(title, title_rect, fonts.body, theme.text, DT_LEFT);
            p.block(hint, hint_rect, fonts.caption, color);
        }
        None => {
            let title_rect = RectF {
                left,
                top: rect.top,
                right: title_right,
                bottom: rect.bottom,
            };
            p.text(title, title_rect, fonts.body, theme.text, DT_LEFT);
        }
    }
}

pub fn toggle(p: &mut Painter, theme: &Theme, rect: RectF, t: f32, hover: bool, s: f32) {
    let radius = rect.height() * 0.5;
    let off_fill = if hover {
        theme.control_hover
    } else {
        theme.control
    };
    let fill = mix(off_fill, theme.accent, t);
    p.rect(rect, radius, fill, 1.0);
    p.stroke(rect, radius, s, theme.text_dim, 1.0 - t);
    let knob_radius = (6.0 + t * 1.0 + if hover { 0.6 } else { 0.0 }) * s;
    let travel = rect.width() - radius * 2.0;
    let cx = rect.left + radius + travel * t;
    let cy = (rect.top + rect.bottom) * 0.5;
    let knob = mix(theme.text_dim, theme.on_accent, t);
    p.circle(cx, cy, knob_radius, knob, 1.0);
}

pub fn slider(p: &mut Painter, theme: &Theme, track: RectF, value: f32, active: bool, s: f32) {
    let half = track.height() * 0.5;
    p.rect(track, half, theme.track, 1.0);
    let x = track.left + track.width() * value.clamp(0.0, 1.0);
    let fill = RectF {
        right: x.max(track.left + half * 2.0),
        ..track
    };
    p.rect(fill, half, theme.accent, 1.0);
    let cy = (track.top + track.bottom) * 0.5;
    p.circle(x, cy + 0.8 * s, 10.0 * s, [0.0, 0.0, 0.0], 0.16);
    p.circle(x, cy, 10.0 * s, theme.thumb, 1.0);
    let inner = if active { 6.5 } else { 5.0 } * s;
    p.circle(x, cy, inner, theme.accent, 1.0);
}

pub fn field(p: &mut Painter, theme: &Theme, fonts: &UiFonts, rect: RectF, f: &Field, s: f32) {
    let radius = 5.0 * s;
    let fill = if f.hover || f.focus {
        theme.control_hover
    } else {
        theme.control
    };
    p.rect(rect, radius, fill, 1.0);
    if f.error {
        p.stroke(rect, radius, 1.5 * s, theme.danger, 1.0);
    } else if f.focus {
        p.stroke(rect, radius, 1.5 * s, theme.accent, 1.0);
        let underline = RectF {
            top: rect.bottom - 2.0 * s,
            ..rect.inset(1.5 * s)
        };
        p.rect(underline, s, theme.accent, 1.0);
    } else {
        p.stroke(rect, radius, s, theme.border, theme.border_strength);
    }
    let pad = 12.0 * s;
    let glyph_width = if f.glyph.is_some() { 26.0 * s } else { 0.0 };
    let text_rect = RectF {
        left: rect.left + pad,
        right: rect.right - pad - glyph_width,
        ..rect
    };
    let color = if f.dim { theme.text_dim } else { theme.text };
    let font = if f.latin {
        fonts.neutral
    } else {
        fonts.control
    };
    p.text(f.text, text_rect, font, color, DT_LEFT);
    if let Some(glyph) = f.glyph {
        let glyph_rect = RectF {
            left: rect.right - pad - glyph_width,
            right: rect.right - pad * 0.6,
            ..rect
        };
        p.text(
            &glyph.to_string(),
            glyph_rect,
            fonts.glyph_small,
            theme.text_dim,
            DT_RIGHT,
        );
    }
}

pub fn theme_card(
    p: &mut Painter,
    current: &Theme,
    sample: &Theme,
    fonts: &UiFonts,
    rect: RectF,
    name: &str,
    selected: bool,
    hover: bool,
    s: f32,
) {
    let swatch = RectF {
        bottom: rect.bottom - THEME_LABEL_HEIGHT * s,
        ..rect
    };
    let radius = 8.0 * s;
    if hover && !selected {
        p.rect(
            swatch.inset(-3.0 * s),
            radius + 3.0 * s,
            current.row_hover,
            1.0,
        );
    }
    p.rect(swatch, radius, sample.window, 1.0);
    p.stroke(
        swatch,
        radius,
        s,
        current.border,
        current.border_strength * 1.4,
    );

    let card_height = (swatch.height() - 16.0 * s).min(28.0 * s);
    let card = RectF::new(
        swatch.left + 9.0 * s,
        swatch.top + (swatch.height() - card_height) * 0.5,
        swatch.width() - 18.0 * s,
        card_height,
    );
    p.shadow(card, 5.0 * s, 6.0 * s, 2.0 * s, sample.shadow * 0.6);
    p.rect(card, 5.0 * s, sample.row, 1.0);
    p.stroke(card, 5.0 * s, s, sample.border, sample.border_strength);
    let cy = (card.top + card.bottom) * 0.5;
    p.circle(card.left + 10.0 * s, cy, 5.0 * s, sample.accent, 1.0);
    let track = RectF::new(
        card.left + 21.0 * s,
        cy - 1.5 * s,
        card.width() - 29.0 * s,
        3.0 * s,
    );
    p.rect(track, 1.5 * s, sample.track, 1.0);
    let fill = RectF {
        right: track.left + track.width() * 0.62,
        ..track
    };
    p.rect(fill, 1.5 * s, sample.accent, 1.0);
    p.circle(fill.right, cy, 3.5 * s, sample.accent, 1.0);

    if selected {
        p.stroke(
            swatch.inset(-3.0 * s),
            radius + 3.0 * s,
            2.0 * s,
            current.accent,
            1.0,
        );
        let (bx, by) = (swatch.right - 2.0 * s, swatch.top + 2.0 * s);
        p.circle(bx, by, 9.0 * s, current.window, 1.0);
        p.circle(bx, by, 7.5 * s, current.accent, 1.0);
        let check = RectF::new(bx - 8.0 * s, by - 8.0 * s, 16.0 * s, 16.0 * s);
        p.text(
            &GLYPH_CHECK.to_string(),
            check,
            fonts.glyph_tiny,
            current.on_accent,
            DT_CENTER,
        );
    }

    let label = RectF {
        top: swatch.bottom + 4.0 * s,
        bottom: rect.bottom,
        ..rect
    };
    let color = if selected {
        current.text
    } else {
        current.text_dim
    };
    let font = if p.text_width(name, fonts.caption) > label.width() - 2.0 * s {
        fonts.caption_small
    } else {
        fonts.caption
    };
    p.text(name, label, font, color, DT_CENTER);
}
