use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    SetBkMode, DT_CENTER, DT_LEFT, DT_RIGHT, HDC, HFONT, TRANSPARENT,
};

use super::canvas::{
    circle, coverage, draw_text, mix, pack, rounded_distance, smoothstep, text_width, unpack,
    Bitmap, RectF, Surface,
};
use super::fonts::{self, Role};
use super::theme::Theme;
use crate::i18n;

pub const BASE_CARD_WIDTH: f32 = 340.0;
const MAX_LEVEL_WIDTH: f32 = 460.0;
const MAX_MESSAGE_WIDTH: f32 = 600.0;
const TEXT_PADDING_RIGHT: f32 = 20.0;
const PERCENT_GAP: f32 = 14.0;
const CARD_HEIGHT: f32 = 78.0;
const CARD_RADIUS: f32 = 10.0;
const MARGIN_X: f32 = 26.0;
const MARGIN_TOP: f32 = 18.0;
const MARGIN_BOTTOM: f32 = 34.0;
const SHADOW_OFFSET: f32 = 7.0;
const SHADOW_BLUR: f32 = 24.0;

const ICON_LEFT: f32 = 18.0;
const ICON_SIZE: f32 = 40.0;
const ICON_RADIUS: f32 = 10.0;
const TEXT_LEFT: f32 = 72.0;
const TITLE_TOP: f32 = 13.0;
const TITLE_BOTTOM: f32 = 36.0;
const GLYPH_SIZE: f32 = 20.0;
const ROW_CENTER: f32 = 54.0;
const BAR_LEFT: f32 = 102.0;
const BAR_HEIGHT: f32 = 4.0;
const THUMB_OUTER: f32 = 9.0;
const THUMB_INNER: f32 = 5.0;
const THUMB_PULSE: f32 = 0.35;

const GLYPH_MUTED: char = '\u{E74F}';
const GLYPH_LEVELS: [char; 3] = ['\u{E993}', '\u{E994}', '\u{E995}'];

pub struct Metrics {
    pub scale: f32,
    pub width: i32,
    pub height: i32,
    pub card_width: i32,
    pub card_height: i32,
    pub margin_x: i32,
    pub margin_top: i32,
    text_right: f32,
}

impl Metrics {
    pub fn new(scale: f32) -> Self {
        Self::with_width(scale, BASE_CARD_WIDTH)
    }

    pub fn with_width(scale: f32, card_base: f32) -> Self {
        let r = |v: f32| (v * scale).round() as i32;
        let card_width = r(card_base);
        let card_height = r(CARD_HEIGHT);
        let margin_x = r(MARGIN_X);
        let margin_top = r(MARGIN_TOP);
        Self {
            scale,
            width: card_width + margin_x * 2,
            height: card_height + margin_top + r(MARGIN_BOTTOM),
            card_width,
            card_height,
            margin_x,
            margin_top,
            text_right: card_base - TEXT_PADDING_RIGHT,
        }
    }

    fn v(&self, value: f32) -> f32 {
        value * self.scale
    }

    fn i(&self, value: f32) -> i32 {
        (value * self.scale).round() as i32
    }
}

pub struct Fonts {
    title: HFONT,
    body: HFONT,
    glyph: HFONT,
    letter: HFONT,
    badge: HFONT,
}

impl Fonts {
    pub fn new(dc: HDC, metrics: &Metrics) -> Self {
        Self {
            title: fonts::create(dc, Role::Display, metrics.i(15.0), 600),
            body: fonts::create(dc, Role::Text, metrics.i(13.0), 400),
            glyph: fonts::create(dc, Role::Glyph, metrics.i(16.0), 400),
            letter: fonts::create(dc, Role::Display, metrics.i(20.0), 600),
            badge: fonts::create(dc, Role::Glyph, metrics.i(20.0), 400),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        fonts::delete(&[self.title, self.body, self.glyph, self.letter, self.badge]);
    }
}

pub enum Body<'a> {
    Level { volume: f32, muted: bool },
    Message(&'a str),
}

pub struct Scene<'a> {
    pub title: &'a str,
    pub body: Body<'a>,
    pub icon: Option<&'a Bitmap>,
    pub badge: Option<char>,
    pub theme: &'a Theme,
    pub pulse: f32,
}

fn volume_glyph(volume: f32, muted: bool) -> char {
    if muted || (volume * 100.0).round() <= 0.0 {
        GLYPH_MUTED
    } else if volume < 0.34 {
        GLYPH_LEVELS[0]
    } else if volume < 0.67 {
        GLYPH_LEVELS[1]
    } else {
        GLYPH_LEVELS[2]
    }
}

pub fn draw(surface: &mut Surface, m: &Metrics, fonts: &Fonts, scene: &Scene) {
    let theme = scene.theme;
    let ox = m.margin_x;
    let oy = m.margin_top;
    let rect = |l: f32, t: f32, r: f32, b: f32| RECT {
        left: ox + m.i(l),
        top: oy + m.i(t),
        right: ox + m.i(r),
        bottom: oy + m.i(b),
    };

    let (width, height) = (surface.width, surface.height);
    let card_h = m.card_height as f32;
    {
        let pixels = surface.pixels();
        for y in 0..height {
            let t = ((y - oy) as f32 / card_h).clamp(0.0, 1.0);
            let row = pack(mix(theme.card_top, theme.card_bottom, t));
            pixels[(y * width) as usize..((y + 1) * width) as usize].fill(row);
        }
    }

    let icon_rect = RectF::new(
        m.v(ICON_LEFT),
        (card_h - m.v(ICON_SIZE)) * 0.5,
        m.v(ICON_SIZE),
        m.v(ICON_SIZE),
    );
    if scene.icon.is_none() {
        let pixels = surface.pixels();
        let tile = icon_rect;
        for y in tile.top.floor() as i32..tile.bottom.ceil() as i32 {
            for x in tile.left.floor() as i32..tile.right.ceil() as i32 {
                let index = ((y + oy) * width + x + ox) as usize;
                let amount = coverage(x as f32 + 0.5, y as f32 + 0.5, tile, m.v(ICON_RADIUS));
                if amount > 0.0 {
                    let base = unpack(pixels[index]);
                    let tint = mix(
                        theme.accent_soft,
                        theme.accent,
                        (y as f32 - tile.top) / (tile.bottom - tile.top),
                    );
                    pixels[index] = pack(mix(base, tint, amount));
                }
            }
        }
    }

    let dc = surface.dc;
    unsafe {
        SetBkMode(dc, TRANSPARENT);
    }

    if scene.icon.is_none() {
        let letter = scene
            .title
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".into());
        let tile = RECT {
            left: ox + icon_rect.left.round() as i32,
            top: oy + icon_rect.top.round() as i32,
            right: ox + icon_rect.right.round() as i32,
            bottom: oy + icon_rect.bottom.round() as i32,
        };
        match scene.badge {
            Some(glyph) => draw_text(
                dc,
                &glyph.to_string(),
                tile,
                fonts.badge,
                [255.0, 255.0, 255.0],
                DT_CENTER,
            ),
            None => draw_text(
                dc,
                &letter,
                tile,
                fonts.letter,
                [255.0, 255.0, 255.0],
                DT_CENTER,
            ),
        }
    }

    let title_rect = rect(TEXT_LEFT, TITLE_TOP, m.text_right, TITLE_BOTTOM);
    match &scene.body {
        Body::Level { volume, muted } => {
            let label = percent_label(*volume, *muted);
            let label_width = text_width(dc, &label, fonts.title) + m.i(PERCENT_GAP);
            let percent_color = if *muted { theme.text_dim } else { theme.text };
            draw_text(
                dc,
                scene.title,
                RECT {
                    right: title_rect.right - label_width,
                    ..title_rect
                },
                fonts.title,
                theme.text,
                DT_LEFT,
            );
            draw_text(dc, &label, title_rect, fonts.title, percent_color, DT_RIGHT);
            let half = GLYPH_SIZE * 0.5;
            let glyph_rect = rect(
                TEXT_LEFT - 2.0,
                ROW_CENTER - half,
                TEXT_LEFT - 2.0 + GLYPH_SIZE,
                ROW_CENTER + half,
            );
            let glyph = volume_glyph(*volume, *muted).to_string();
            draw_text(
                dc,
                &glyph,
                glyph_rect,
                fonts.glyph,
                theme.text_dim,
                DT_CENTER,
            );
        }
        Body::Message(message) => {
            draw_text(
                dc,
                scene.title,
                title_rect,
                fonts.title,
                theme.text,
                DT_LEFT,
            );
            let row = rect(
                TEXT_LEFT,
                ROW_CENTER - 11.0,
                m.text_right,
                ROW_CENTER + 11.0,
            );
            draw_text(dc, message, row, fonts.body, theme.text_dim, DT_LEFT);
        }
    }

    composite(surface, m, scene, icon_rect);
}

fn composite(surface: &mut Surface, m: &Metrics, scene: &Scene, icon_rect: RectF) {
    let theme = scene.theme;
    let s = m.scale;
    let width = surface.width;
    let height = surface.height;
    let ox = m.margin_x as f32;
    let oy = m.margin_top as f32;
    let card = RectF::new(0.0, 0.0, m.card_width as f32, m.card_height as f32);
    let inner = card.inset(s);
    let radius = m.v(CARD_RADIUS);
    let shadow_offset = m.v(SHADOW_OFFSET);
    let blur = m.v(SHADOW_BLUR);

    let bar = match scene.body {
        Body::Level { volume, muted } => {
            let half = m.v(BAR_HEIGHT) * 0.5;
            let track = RectF {
                left: m.v(BAR_LEFT),
                top: m.v(ROW_CENTER) - half,
                right: m.v(m.text_right),
                bottom: m.v(ROW_CENTER) + half,
            };
            let fill_x = track.left + (track.right - track.left) * volume.clamp(0.0, 1.0);
            Some((track, half, fill_x, muted))
        }
        Body::Message(_) => None,
    };
    let thumb_outer = m.v(THUMB_OUTER);
    let thumb_inner = m.v(THUMB_INNER) * (1.0 + THUMB_PULSE * scene.pulse);
    let icon = scene.icon;

    let pixels = surface.pixels();
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            let px = x as f32 + 0.5 - ox;
            let py = y as f32 + 0.5 - oy;

            let shadow_distance = rounded_distance(px, py - shadow_offset, card, radius);
            let shadow =
                theme.shadow * (1.0 - smoothstep(-blur * 0.25, blur, shadow_distance)).powi(2);
            let alpha = coverage(px, py, card, radius);
            if alpha <= 0.0 {
                pixels[index] = ((shadow * 255.0).round() as u32) << 24;
                continue;
            }

            let mut color = unpack(pixels[index]);
            let edge = 1.0 - coverage(px, py, inner, (radius - s).max(0.0));
            let top_light = 1.0 + 0.6 * (1.0 - (py / card.bottom).clamp(0.0, 1.0));
            color = mix(
                color,
                theme.border,
                edge * theme.border_strength * top_light,
            );

            if let Some(bitmap) = icon {
                if icon_rect.contains(px, py, 0.0) {
                    let ix = (px - icon_rect.left) as i32;
                    let iy = (py - icon_rect.top) as i32;
                    if ix >= 0 && iy >= 0 && ix < bitmap.size && iy < bitmap.size {
                        let p = bitmap.pixels[(iy * bitmap.size + ix) as usize];
                        let a = ((p >> 24) & 0xFF) as f32 / 255.0;
                        let src = unpack(p);
                        color = [
                            src[0] + color[0] * (1.0 - a),
                            src[1] + color[1] * (1.0 - a),
                            src[2] + color[2] * (1.0 - a),
                        ];
                    }
                }
            }

            if let Some((track, half, fill_x, muted)) = bar {
                if track.contains(px, py, thumb_outer + 3.0 * s) {
                    let cy = (track.top + track.bottom) * 0.5;
                    color = mix(color, theme.track, coverage(px, py, track, half));
                    let tint = if muted {
                        theme.muted
                    } else {
                        let t = ((px - track.left) / (track.right - track.left)).clamp(0.0, 1.0);
                        mix(theme.accent_soft, theme.accent, t.sqrt())
                    };
                    if fill_x > track.left {
                        let fill = RectF {
                            right: fill_x.max(track.left + half * 2.0),
                            ..track
                        };
                        color = mix(color, tint, coverage(px, py, fill, half));
                    }
                    let ring = circle(px, py, fill_x, cy + s * 0.8, thumb_outer + s);
                    color = mix(color, [0.0, 0.0, 0.0], ring * 0.18);
                    let outer = circle(px, py, fill_x, cy, thumb_outer);
                    color = mix(color, theme.thumb, outer);
                    let rim = outer - circle(px, py, fill_x, cy, thumb_outer - s);
                    color = mix(color, theme.border, rim * theme.border_strength * 1.5);
                    color = mix(color, tint, circle(px, py, fill_x, cy, thumb_inner));
                }
            }

            let total = alpha + shadow * (1.0 - alpha);
            let premultiplied = color.map(|c| c * alpha);
            pixels[index] = (((total * 255.0).round() as u32) << 24) | pack(premultiplied);
        }
    }
}

pub fn icon_pixels(scale: f32) -> i32 {
    (ICON_SIZE * scale).round() as i32
}

fn percent_label(volume: f32, muted: bool) -> String {
    let percent = format!("{}%", (volume * 100.0).round() as i32);
    if muted {
        format!("{}  {percent}", i18n::text().muted)
    } else {
        percent
    }
}

pub fn required_width(dc: HDC, fonts: &Fonts, scale: f32, title: &str, body: &Body) -> f32 {
    let width = |text: &str, font: HFONT| text_width(dc, text, font) as f32 / scale;
    let (needed, max) = match body {
        Body::Level { muted, .. } => (
            width(title, fonts.title)
                + PERCENT_GAP
                + width(&percent_label(1.0, *muted), fonts.title),
            MAX_LEVEL_WIDTH,
        ),
        Body::Message(message) => (
            width(title, fonts.title).max(width(message, fonts.body)),
            MAX_MESSAGE_WIDTH,
        ),
    };
    (TEXT_LEFT + needed + TEXT_PADDING_RIGHT + 2.0)
        .ceil()
        .clamp(BASE_CARD_WIDTH, max)
}
