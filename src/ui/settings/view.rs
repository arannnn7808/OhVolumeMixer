#![allow(clippy::too_many_arguments)]

use windows::Win32::Graphics::Gdi::{DT_CENTER, DT_LEFT, DT_RIGHT, HDC, HFONT};

use super::widgets::{self, Field, GLYPH_CHEVRON};
use super::Settings;
use crate::config::{OSD_RANGE, STEP_RANGE};
use crate::i18n::{self, LANGUAGES};
use crate::input::hotkey;
use crate::ui::canvas::{Bitmap, RectF, Surface};
use crate::ui::fonts::{self, Role, CHOICES};
use crate::ui::painter::Painter;
use crate::ui::render::{self, Body, Metrics, Scene};
use crate::ui::theme::{self, Theme};

pub const WIDTH: f32 = 700.0;
pub const HEIGHT: f32 = 610.0;
const SIDEBAR: f32 = 206.0;
const PANEL_LEFT: f32 = 222.0;
const PANEL_RIGHT: f32 = 678.0;
const ROWS_TOP: f32 = 74.0;
const ROW_HEIGHT: f32 = 64.0;
const ROW_GAP: f32 = 6.0;
const NAV_TOP: f32 = 86.0;
const NAV_HEIGHT: f32 = 38.0;
const NAV_GAP: f32 = 4.0;
const CONTROL_WIDTH: f32 = 220.0;
const CONTROL_HEIGHT: f32 = 32.0;
const SLIDER_WIDTH: f32 = 148.0;
const FIELD_RESERVE: f32 = 16.0 + CONTROL_WIDTH + 12.0;
const TOGGLE_RESERVE: f32 = 16.0 + 40.0 + 12.0;
const SLIDER_RESERVE: f32 = 26.0 + SLIDER_WIDTH + 58.0 + 8.0;
const DROPDOWN_ITEM: f32 = 32.0;
const PREVIEW_TOP: f32 = 50.0;
const THEMES_LABEL_TOP: f32 = 260.0;
const THEMES_TOP: f32 = 288.0;
const THEME_COLUMNS: usize = 5;
const THEME_GAP: f32 = 10.0;
const THEME_CELL: f32 = 66.0;
const FONT_ROW_TOP: f32 = 186.0;
const PREVIEW_TITLE: &str = "OhVolumeMixer";
const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

const GLYPH_GENERAL: char = '\u{E713}';
const GLYPH_SHORTCUTS: char = '\u{E765}';
const GLYPH_APPEARANCE: char = '\u{E790}';
const GLYPH_LANGUAGE: char = '\u{E774}';
const GLYPH_STARTUP: char = '\u{E7E8}';
const GLYPH_UPDATE: char = '\u{E895}';
const GLYPH_STEP: char = '\u{E767}';
const GLYPH_DURATION: char = '\u{E916}';
const GLYPH_UP: char = '\u{E995}';
const GLYPH_DOWN: char = '\u{E993}';
const GLYPH_MUTE: char = '\u{E74F}';
const GLYPH_WHEEL: char = '\u{E962}';
const GLYPH_FONT: char = '\u{E8D2}';

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    General,
    Shortcuts,
    Appearance,
}

pub const SECTIONS: [Section; 3] = [Section::General, Section::Shortcuts, Section::Appearance];

impl Section {
    pub fn index(self) -> usize {
        SECTIONS.iter().position(|s| *s == self).unwrap_or(0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToggleId {
    Startup,
    AutoUpdate,
    Wheel,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SliderId {
    Step,
    Duration,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Nav(Section),
    Language,
    Font,
    Item(usize),
    Toggle(ToggleId),
    Slider(SliderId),
    Hotkey(usize),
    Theme(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DropdownKind {
    Language,
    Font,
}

#[derive(Default)]
pub struct Frame {
    pub hits: Vec<(Hit, RectF)>,
    pub tracks: [Option<RectF>; 2],
    pub dropdown: Option<RectF>,
    pub dropdown_visible: usize,
}

pub struct UiFonts {
    pub title: HFONT,
    pub app: HFONT,
    pub nav: HFONT,
    pub body: HFONT,
    pub caption: HFONT,
    pub caption_small: HFONT,
    pub control: HFONT,
    pub neutral: HFONT,
    pub glyph: HFONT,
    pub glyph_small: HFONT,
    pub glyph_tiny: HFONT,
    pub samples: Vec<HFONT>,
}

impl UiFonts {
    pub fn new(dc: HDC, s: f32) -> Self {
        let px = |v: f32| (v * s).round() as i32;
        Self {
            title: fonts::create(dc, Role::Display, px(26.0), 600),
            app: fonts::create(dc, Role::Display, px(15.0), 600),
            nav: fonts::create(dc, Role::Text, px(14.0), 400),
            body: fonts::create(dc, Role::Text, px(14.0), 400),
            caption: fonts::create(dc, Role::Text, px(12.0), 400),
            caption_small: fonts::create(dc, Role::Text, px(10.5), 400),
            control: fonts::create(dc, Role::Text, px(13.5), 400),
            neutral: fonts::create(dc, Role::Neutral, px(13.5), 400),
            glyph: fonts::create(dc, Role::Glyph, px(16.0), 400),
            glyph_small: fonts::create(dc, Role::Glyph, px(11.0), 400),
            glyph_tiny: fonts::create(dc, Role::Glyph, px(9.0), 700),
            samples: (0..CHOICES.len())
                .map(|i| fonts::sample(dc, i, px(14.0)))
                .collect(),
        }
    }
}

impl Drop for UiFonts {
    fn drop(&mut self) {
        fonts::delete(&[
            self.title,
            self.app,
            self.nav,
            self.body,
            self.caption,
            self.caption_small,
            self.control,
            self.neutral,
            self.glyph,
            self.glyph_small,
            self.glyph_tiny,
        ]);
        fonts::delete(&self.samples);
    }
}

pub struct Preview {
    pub metrics: Metrics,
    pub surface: Surface,
    pub fonts: render::Fonts,
    pub icon: Bitmap,
}

impl Preview {
    pub fn new(s: f32, theme: &Theme) -> Option<Self> {
        let metrics = Metrics::new(s);
        let surface = Surface::new(metrics.width, metrics.height)?;
        let fonts = render::Fonts::new(surface.dc, &metrics);
        let icon = crate::ui::icon::bitmap(render::icon_pixels(s), Some(theme.accent));
        Some(Self {
            metrics,
            surface,
            fonts,
            icon,
        })
    }
}

fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

struct Ctx<'a> {
    st: &'a Settings,
    fonts: &'a UiFonts,
    s: f32,
}

impl Ctx<'_> {
    fn v(&self, value: f32) -> f32 {
        value * self.s
    }

    fn hovered(&self, hit: Hit) -> bool {
        self.st.hover == Some(hit) && self.st.dropdown.is_none()
    }

    fn next_row(&self, p: &Painter, y: &mut f32, reserve: f32, hint: Option<&str>) -> RectF {
        let left = self.v(PANEL_LEFT);
        let right = self.v(PANEL_RIGHT);
        let text_width = right - self.v(reserve) - (left + self.v(widgets::ROW_TEXT_INSET));
        let height = match hint {
            Some(hint) => {
                let lines = p.block_height(hint, self.fonts.caption, text_width);
                (self.v(widgets::ROW_HINT_TOP + widgets::ROW_HINT_BOTTOM) + lines)
                    .max(self.v(ROW_HEIGHT))
            }
            None => self.v(ROW_HEIGHT),
        };
        let rect = RectF::new(left, *y, right - left, height);
        *y += height + self.v(ROW_GAP);
        rect
    }

    fn title_right(&self, row: RectF, reserve: f32) -> f32 {
        row.right - self.v(reserve)
    }

    fn control_rect(&self, row: RectF, width: f32) -> RectF {
        let cy = (row.top + row.bottom) * 0.5;
        RectF::new(
            row.right - self.v(16.0 + width),
            cy - self.v(CONTROL_HEIGHT) * 0.5,
            self.v(width),
            self.v(CONTROL_HEIGHT),
        )
    }
}

pub fn draw(
    st: &Settings,
    surface: &mut Surface,
    fonts: &UiFonts,
    preview: Option<&mut Preview>,
) -> Frame {
    let s = st.scale;
    let ctx = Ctx { st, fonts, s };
    let mut frame = Frame::default();
    let mut p = Painter::new(surface);
    let theme = &st.theme;
    let text = i18n::text();

    p.fill(theme.window);
    sidebar(&mut p, &ctx, &mut frame);

    let title_rect = RectF::new(
        ctx.v(PANEL_LEFT + 2.0),
        ctx.v(14.0),
        ctx.v(PANEL_RIGHT - PANEL_LEFT),
        ctx.v(48.0),
    );
    let title = match st.section {
        Section::General => text.general,
        Section::Shortcuts => text.shortcuts,
        Section::Appearance => text.appearance,
    };
    p.text(title, title_rect, fonts.title, theme.text, DT_LEFT);

    match st.section {
        Section::General => general(&mut p, &ctx, &mut frame),
        Section::Shortcuts => shortcuts(&mut p, &ctx, &mut frame),
        Section::Appearance => appearance(&mut p, &ctx, &mut frame, preview),
    }

    let panel = RectF::new(ctx.v(SIDEBAR), 0.0, ctx.v(WIDTH - SIDEBAR), ctx.v(HEIGHT));
    p.fade(panel, theme.window, 1.0 - ease(st.section_t));

    if let Some(kind) = st.dropdown {
        dropdown(&mut p, &ctx, &mut frame, kind);
    }
    frame
}

fn sidebar(p: &mut Painter, ctx: &Ctx, frame: &mut Frame) {
    let st = ctx.st;
    let theme = &st.theme;
    let text = i18n::text();
    let s = ctx.s;

    let icon_size = (28.0 * s).round() as i32;
    let icon = crate::ui::icon::bitmap(icon_size, Some(theme.accent));
    p.bitmap(&icon, ctx.v(22.0), ctx.v(24.0));
    let app_rect = RectF::new(ctx.v(60.0), ctx.v(22.0), ctx.v(SIDEBAR - 66.0), ctx.v(32.0));
    p.text(
        "OhVolumeMixer",
        app_rect,
        ctx.fonts.app,
        theme.text,
        DT_LEFT,
    );

    let labels = [text.general, text.shortcuts, text.appearance];
    let glyphs = [GLYPH_GENERAL, GLYPH_SHORTCUTS, GLYPH_APPEARANCE];
    for (i, section) in SECTIONS.iter().enumerate() {
        let top = ctx.v(NAV_TOP + i as f32 * (NAV_HEIGHT + NAV_GAP));
        let rect = RectF::new(ctx.v(12.0), top, ctx.v(SIDEBAR - 22.0), ctx.v(NAV_HEIGHT));
        let selected = st.section == *section;
        if selected {
            p.rect(rect, 6.0 * s, theme.row, 1.0);
        } else if ctx.hovered(Hit::Nav(*section)) {
            p.rect(rect, 6.0 * s, theme.row_hover, 1.0);
        }
        let glyph_rect = RectF {
            left: rect.left + ctx.v(12.0),
            right: rect.left + ctx.v(36.0),
            ..rect
        };
        p.text(
            &glyphs[i].to_string(),
            glyph_rect,
            ctx.fonts.glyph,
            theme.text,
            DT_CENTER,
        );
        let label_rect = RectF {
            left: rect.left + ctx.v(44.0),
            right: rect.right - ctx.v(4.0),
            ..rect
        };
        let font = if p.text_width(labels[i], ctx.fonts.nav) > label_rect.width() {
            ctx.fonts.caption
        } else {
            ctx.fonts.nav
        };
        p.text(labels[i], label_rect, font, theme.text, DT_LEFT);
        frame.hits.push((Hit::Nav(*section), rect));
    }

    let indicator_top = ctx.v(NAV_TOP + st.nav_position * (NAV_HEIGHT + NAV_GAP) + 10.0);
    let indicator = RectF::new(
        ctx.v(12.0),
        indicator_top,
        ctx.v(3.0),
        ctx.v(NAV_HEIGHT - 20.0),
    );
    p.rect(indicator, 1.5 * s, theme.accent, 1.0);

    let version = RectF::new(
        ctx.v(24.0),
        ctx.v(HEIGHT - 38.0),
        ctx.v(SIDEBAR - 30.0),
        ctx.v(20.0),
    );
    p.text(VERSION, version, ctx.fonts.caption, theme.text_dim, DT_LEFT);
}

fn language_label(code: &str) -> &'static str {
    i18n::index_of(code)
        .map(|i| LANGUAGES[i].text.name)
        .unwrap_or(i18n::text().system_language)
}

fn general(p: &mut Painter, ctx: &Ctx, frame: &mut Frame) {
    let st = ctx.st;
    let theme = &st.theme;
    let text = i18n::text();
    let s = ctx.s;

    let mut y = ctx.v(ROWS_TOP);
    let row = ctx.next_row(p, &mut y, FIELD_RESERVE, None);
    let control = ctx.control_rect(row, CONTROL_WIDTH);
    widgets::row(
        p,
        theme,
        ctx.fonts,
        row,
        GLYPH_LANGUAGE,
        text.language,
        None,
        ctx.title_right(row, FIELD_RESERVE),
        false,
        s,
    );
    let field = Field {
        text: language_label(&st.cfg.language),
        dim: false,
        glyph: Some(GLYPH_CHEVRON),
        latin: false,
        hover: ctx.hovered(Hit::Language),
        focus: st.dropdown == Some(DropdownKind::Language),
        error: false,
    };
    widgets::field(p, theme, ctx.fonts, control, &field, s);
    frame.hits.push((Hit::Language, control));

    let row = ctx.next_row(p, &mut y, TOGGLE_RESERVE, None);
    let hit = Hit::Toggle(ToggleId::Startup);
    let toggle = ctx.control_rect(row, 40.0);
    let toggle = RectF {
        top: toggle.top + ctx.v(6.0),
        bottom: toggle.bottom - ctx.v(6.0),
        ..toggle
    };
    widgets::row(
        p,
        theme,
        ctx.fonts,
        row,
        GLYPH_STARTUP,
        text.start_with_windows,
        None,
        ctx.title_right(row, TOGGLE_RESERVE),
        ctx.hovered(hit),
        s,
    );
    widgets::toggle(p, theme, toggle, st.toggles[0], ctx.hovered(hit), s);
    frame.hits.push((hit, row));

    let row = ctx.next_row(p, &mut y, TOGGLE_RESERVE, Some(text.auto_update_hint));
    let hit = Hit::Toggle(ToggleId::AutoUpdate);
    let toggle = ctx.control_rect(row, 40.0);
    let toggle = RectF {
        top: toggle.top + ctx.v(6.0),
        bottom: toggle.bottom - ctx.v(6.0),
        ..toggle
    };
    widgets::row(
        p,
        theme,
        ctx.fonts,
        row,
        GLYPH_UPDATE,
        text.auto_update,
        Some((text.auto_update_hint, theme.text_dim)),
        ctx.title_right(row, TOGGLE_RESERVE),
        ctx.hovered(hit),
        s,
    );
    widgets::toggle(p, theme, toggle, st.toggles[2], ctx.hovered(hit), s);
    frame.hits.push((hit, row));

    let step_value = format!("{} %", st.cfg.step);
    let step_fraction = (st.cfg.step - STEP_RANGE.0) as f32 / (STEP_RANGE.1 - STEP_RANGE.0) as f32;
    slider_row(
        p,
        ctx,
        frame,
        &mut y,
        GLYPH_STEP,
        text.volume_step,
        text.volume_step_hint,
        &step_value,
        step_fraction,
        SliderId::Step,
    );

    let duration_value = format!("{:.1} s", st.cfg.osd_ms as f32 / 1000.0);
    let duration_fraction =
        (st.cfg.osd_ms - OSD_RANGE.0) as f32 / (OSD_RANGE.1 - OSD_RANGE.0) as f32;
    slider_row(
        p,
        ctx,
        frame,
        &mut y,
        GLYPH_DURATION,
        text.osd_duration,
        text.osd_duration_hint,
        &duration_value,
        duration_fraction,
        SliderId::Duration,
    );
}

fn slider_row(
    p: &mut Painter,
    ctx: &Ctx,
    frame: &mut Frame,
    y: &mut f32,
    glyph: char,
    title: &str,
    hint: &str,
    value: &str,
    fraction: f32,
    id: SliderId,
) {
    let st = ctx.st;
    let theme = &st.theme;
    let row = ctx.next_row(p, y, SLIDER_RESERVE, Some(hint));
    let cy = (row.top + row.bottom) * 0.5;
    let track = RectF::new(
        row.right - ctx.v(26.0 + SLIDER_WIDTH),
        cy - ctx.v(2.0),
        ctx.v(SLIDER_WIDTH),
        ctx.v(4.0),
    );
    let value_rect = RectF::new(track.left - ctx.v(58.0), row.top, ctx.v(44.0), row.height());
    widgets::row(
        p,
        theme,
        ctx.fonts,
        row,
        glyph,
        title,
        Some((hint, theme.text_dim)),
        ctx.title_right(row, SLIDER_RESERVE),
        false,
        ctx.s,
    );
    p.text(
        value,
        value_rect,
        ctx.fonts.control,
        theme.text_dim,
        DT_RIGHT,
    );
    let active = st.drag == Some(id) || ctx.hovered(Hit::Slider(id));
    widgets::slider(p, theme, track, fraction, active, ctx.s);
    let area = RectF {
        top: row.top,
        bottom: row.bottom,
        left: track.left - ctx.v(10.0),
        right: track.right + ctx.v(10.0),
    };
    frame.hits.push((Hit::Slider(id), area));
    frame.tracks[id as usize] = Some(track);
}

fn shortcuts(p: &mut Painter, ctx: &Ctx, frame: &mut Frame) {
    let st = ctx.st;
    let theme = &st.theme;
    let text = i18n::text();
    let s = ctx.s;

    let mut y = ctx.v(ROWS_TOP);
    let row = ctx.next_row(p, &mut y, TOGGLE_RESERVE, Some(text.wheel_hint));
    let hit = Hit::Toggle(ToggleId::Wheel);
    let toggle = ctx.control_rect(row, 40.0);
    let toggle = RectF {
        top: toggle.top + ctx.v(6.0),
        bottom: toggle.bottom - ctx.v(6.0),
        ..toggle
    };
    widgets::row(
        p,
        theme,
        ctx.fonts,
        row,
        GLYPH_WHEEL,
        text.wheel,
        Some((text.wheel_hint, theme.text_dim)),
        ctx.title_right(row, TOGGLE_RESERVE),
        ctx.hovered(hit),
        s,
    );
    widgets::toggle(p, theme, toggle, st.toggles[1], ctx.hovered(hit), s);
    frame.hits.push((hit, row));

    let entries = [
        (GLYPH_UP, text.volume_up, &st.cfg.hotkey_up),
        (GLYPH_DOWN, text.volume_down, &st.cfg.hotkey_down),
        (GLYPH_MUTE, text.mute, &st.cfg.hotkey_mute),
    ];
    for (i, (glyph, title, value)) in entries.iter().enumerate() {
        let capturing = st.capture == Some(i);
        let error = st.report.hotkey_errors[i] && !capturing;
        let hint = if capturing {
            Some((text.capture_hint, theme.text_dim))
        } else if error {
            Some((text.in_use, theme.danger))
        } else {
            None
        };
        let row = ctx.next_row(p, &mut y, FIELD_RESERVE, hint.map(|(h, _)| h));
        let control = ctx.control_rect(row, CONTROL_WIDTH);
        widgets::row(
            p,
            theme,
            ctx.fonts,
            row,
            *glyph,
            title,
            hint,
            ctx.title_right(row, FIELD_RESERVE),
            false,
            s,
        );

        let partial;
        let shown;
        let (label, dim) = if capturing {
            if st.capture_mask != 0 {
                partial = format!(
                    "{} + …",
                    hotkey::display(&hotkey::modifiers_text(st.capture_mask))
                );
                (partial.as_str(), false)
            } else {
                (text.press_keys, true)
            }
        } else if value.trim().is_empty() {
            (text.not_set, true)
        } else {
            shown = hotkey::display(value);
            (shown.as_str(), false)
        };
        let field = Field {
            text: label,
            dim,
            glyph: None,
            latin: !dim,
            hover: ctx.hovered(Hit::Hotkey(i)),
            focus: capturing,
            error,
        };
        widgets::field(p, theme, ctx.fonts, control, &field, s);
        frame.hits.push((Hit::Hotkey(i), control));
    }
}

fn appearance(p: &mut Painter, ctx: &Ctx, frame: &mut Frame, preview: Option<&mut Preview>) {
    let st = ctx.st;
    let theme = &st.theme;
    let text = i18n::text();
    let s = ctx.s;

    if let Some(preview) = preview {
        let scene = Scene {
            title: PREVIEW_TITLE,
            body: Body::Level {
                volume: st.preview_volume,
                muted: false,
            },
            icon: Some(&preview.icon),
            badge: None,
            theme,
            pulse: st.preview_pulse,
        };
        render::draw(
            &mut preview.surface,
            &preview.metrics,
            &preview.fonts,
            &scene,
        );
        let panel_width = ctx.v(PANEL_RIGHT - PANEL_LEFT);
        let x = ctx.v(PANEL_LEFT) + (panel_width - preview.metrics.width as f32) * 0.5;
        p.surface(
            &mut preview.surface,
            x.round() as i32,
            ctx.v(PREVIEW_TOP).round() as i32,
        );
    }

    let label = RectF::new(
        ctx.v(PANEL_LEFT + 2.0),
        ctx.v(THEMES_LABEL_TOP),
        ctx.v(200.0),
        ctx.v(24.0),
    );
    p.text(text.theme, label, ctx.fonts.body, theme.text, DT_LEFT);

    let width = PANEL_RIGHT - PANEL_LEFT;
    let cell_width = (width - THEME_GAP * (THEME_COLUMNS as f32 - 1.0)) / THEME_COLUMNS as f32;
    for (i, id) in theme::ALL.iter().enumerate() {
        let column = (i % THEME_COLUMNS) as f32;
        let line = (i / THEME_COLUMNS) as f32;
        let rect = RectF::new(
            ctx.v(PANEL_LEFT + column * (cell_width + THEME_GAP)),
            ctx.v(THEMES_TOP + line * (THEME_CELL + THEME_GAP)),
            ctx.v(cell_width),
            ctx.v(THEME_CELL),
        );
        let sample = theme::resolve(*id);
        let selected = theme::ThemeId::from_key(&st.cfg.theme) == *id;
        widgets::theme_card(
            p,
            theme,
            &sample,
            ctx.fonts,
            rect,
            text.themes[i],
            selected,
            ctx.hovered(Hit::Theme(i)),
            s,
        );
        frame.hits.push((Hit::Theme(i), rect));
    }

    let row = RectF::new(
        ctx.v(PANEL_LEFT),
        ctx.v(FONT_ROW_TOP),
        ctx.v(PANEL_RIGHT - PANEL_LEFT),
        ctx.v(ROW_HEIGHT),
    );
    let control = ctx.control_rect(row, CONTROL_WIDTH);
    widgets::row(
        p,
        theme,
        ctx.fonts,
        row,
        GLYPH_FONT,
        text.font,
        None,
        control.left - ctx.v(12.0),
        false,
        s,
    );
    let selected_font = fonts::index_of(&st.cfg.font).unwrap_or(0);
    let field = Field {
        text: CHOICES[selected_font].label,
        dim: false,
        glyph: Some(GLYPH_CHEVRON),
        latin: true,
        hover: ctx.hovered(Hit::Font),
        focus: st.dropdown == Some(DropdownKind::Font),
        error: false,
    };
    widgets::field(p, theme, ctx.fonts, control, &field, s);
    frame.hits.push((Hit::Font, control));
}

pub fn dropdown_count(kind: DropdownKind) -> usize {
    match kind {
        DropdownKind::Language => LANGUAGES.len() + 1,
        DropdownKind::Font => CHOICES.len(),
    }
}

pub fn dropdown_selected(st: &Settings, kind: DropdownKind) -> usize {
    match kind {
        DropdownKind::Language if st.cfg.language == i18n::AUTO => 0,
        DropdownKind::Language => i18n::index_of(&st.cfg.language).map(|i| i + 1).unwrap_or(0),
        DropdownKind::Font => fonts::index_of(&st.cfg.font).unwrap_or(0),
    }
}

fn dropdown(p: &mut Painter, ctx: &Ctx, frame: &mut Frame, kind: DropdownKind) {
    let st = ctx.st;
    let theme = &st.theme;
    let s = ctx.s;
    let anchor = match kind {
        DropdownKind::Language => Hit::Language,
        DropdownKind::Font => Hit::Font,
    };
    let Some(field) = frame
        .hits
        .iter()
        .find(|(h, _)| *h == anchor)
        .map(|(_, r)| *r)
    else {
        return;
    };
    let count = dropdown_count(kind);
    let item = ctx.v(DROPDOWN_ITEM);
    let gap = ctx.v(4.0);
    let fits = |space: f32| (((space - ctx.v(8.0)) / item).floor().max(0.0) as usize).min(count);
    let below = fits(ctx.v(HEIGHT - 12.0) - field.bottom - gap);
    let above = fits(field.top - gap - ctx.v(12.0));
    let open_up = below < count.min(6) && above > below;
    let visible = if open_up { above } else { below }.max(1);
    let height = visible as f32 * item + ctx.v(8.0);
    let top = if open_up {
        field.top - gap - height
    } else {
        field.bottom + gap
    };
    let list = RectF::new(field.left, top, field.width(), height);

    p.shadow(list, 8.0 * s, 18.0 * s, 6.0 * s, theme.shadow * 0.9);
    p.rect(list, 8.0 * s, theme.row, 1.0);
    p.stroke(list, 8.0 * s, s, theme.border, theme.border_strength * 1.3);

    let selected = dropdown_selected(st, kind);
    let first = st.dropdown_scroll.min(count - visible);
    for slot in 0..visible {
        let index = first + slot;
        let rect = RectF::new(
            list.left + ctx.v(4.0),
            list.top + ctx.v(4.0) + slot as f32 * item,
            list.width() - ctx.v(8.0),
            item,
        );
        let hit = Hit::Item(index);
        if index == selected {
            p.rect(rect, 5.0 * s, theme.control_hover, 1.0);
            let pill = RectF::new(
                rect.left,
                rect.top + ctx.v(9.0),
                ctx.v(3.0),
                item - ctx.v(18.0),
            );
            p.rect(pill, 1.5 * s, theme.accent, 1.0);
        } else if st.hover == Some(hit) {
            p.rect(rect, 5.0 * s, theme.row_hover, 1.0);
        }
        let (label, font) = match kind {
            DropdownKind::Language if index == 0 => {
                (i18n::text().system_language, ctx.fonts.neutral)
            }
            DropdownKind::Language => (LANGUAGES[index - 1].text.name, ctx.fonts.neutral),
            DropdownKind::Font => (CHOICES[index].label, ctx.fonts.samples[index]),
        };
        let text_rect = RectF {
            left: rect.left + ctx.v(14.0),
            right: rect.right - ctx.v(8.0),
            ..rect
        };
        p.text(label, text_rect, font, theme.text, DT_LEFT);
        frame.hits.push((hit, rect));
    }

    if count > visible {
        let track_height = list.height() - ctx.v(16.0);
        let thumb_height = track_height * visible as f32 / count as f32;
        let offset = (track_height - thumb_height) * first as f32 / (count - visible) as f32;
        let bar = RectF::new(
            list.right - ctx.v(6.0),
            list.top + ctx.v(8.0) + offset,
            ctx.v(2.5),
            thumb_height,
        );
        p.rect(bar, 1.25 * s, theme.text_dim, 0.6);
    }

    frame.dropdown = Some(list);
    frame.dropdown_visible = visible;
}
