use std::cell::RefCell;
use std::sync::Arc;
use std::time::Instant;

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION,
    MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetForegroundWindow, KillTimer, RegisterClassW, SetTimer,
    SetWindowPos, ShowWindow, UpdateLayeredWindow, HTTRANSPARENT, HWND_TOPMOST, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WM_NCHITTEST, WM_TIMER, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use super::canvas::{resample, Bitmap, Surface};
use super::fonts;
use super::render::{self, Body, Fonts, Metrics, Scene};
use super::theme::{self, Theme};
use crate::app;
use crate::i18n;
use crate::settings;
use crate::system::appinfo::IconImage;

const CLASS_NAME: PCWSTR = w!("OhVolumeMixerOsd");
const TIMER_FRAME: usize = 1;
const FRAME_MS: u32 = 15;
const APPEAR_SECONDS: f32 = 0.26;
const HIDE_SECONDS: f32 = 0.22;
const VALUE_TAU: f32 = 0.07;
const MOVE_TAU: f32 = 0.06;
const PULSE_TAU: f32 = 0.16;
const SLIDE_DISTANCE: f32 = 16.0;
const GLYPH_NOT_FOUND: char = '\u{E946}';
const GLYPH_MULTIPLE: char = '\u{E7C4}';
const SCREEN_MARGIN: f32 = 6.0;
const BOTTOM_OFFSET: f32 = 40.0;

pub enum Status {
    Level {
        volume: f32,
        previous: f32,
        muted: bool,
    },
    NoAudio,
    NotFound,
    Multiple,
}

pub struct OsdInfo {
    pub title: String,
    pub status: Status,
    pub icon: Option<Arc<IconImage>>,
    pub anchor: Option<POINT>,
}

pub fn post(info: OsdInfo) {
    app::post_boxed(app::WM_APP_OSD, Box::new(info));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Hidden,
    Showing,
    Holding,
    Hiding,
}

struct Osd {
    hwnd: HWND,
    metrics: Metrics,
    card_base: f32,
    language: usize,
    font: usize,
    surface: Option<Surface>,
    fonts: Option<Fonts>,
    theme: Theme,
    title: String,
    message: &'static str,
    has_level: bool,
    muted: bool,
    icon_source: Option<Arc<IconImage>>,
    icon: Option<Bitmap>,
    badge: Option<char>,
    phase: Phase,
    progress: f32,
    last_frame: Instant,
    last_update: Instant,
    shown_volume: f32,
    target_volume: f32,
    rendered_volume: f32,
    pulse: f32,
    position: (f32, f32),
    target_position: (f32, f32),
    slide: (f32, f32),
    dirty: bool,
}

thread_local! {
    static OSD: RefCell<Option<Osd>> = const { RefCell::new(None) };
}

fn with_osd(f: impl FnOnce(&mut Osd)) {
    OSD.with(|cell| {
        if let Some(osd) = cell.borrow_mut().as_mut() {
            f(osd);
        }
    });
}

pub fn create(instance: HINSTANCE) -> Result<()> {
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            CLASS_NAME,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        let now = Instant::now();
        let osd = Osd {
            hwnd,
            metrics: Metrics::new(1.0),
            card_base: render::BASE_CARD_WIDTH,
            language: usize::MAX,
            font: usize::MAX,
            surface: None,
            fonts: None,
            theme: theme::current(),
            title: String::new(),
            message: "",
            has_level: false,
            muted: false,
            icon_source: None,
            icon: None,
            badge: None,
            phase: Phase::Hidden,
            progress: 0.0,
            last_frame: now,
            last_update: now,
            shown_volume: 0.0,
            target_volume: 0.0,
            rendered_volume: -1.0,
            pulse: 0.0,
            position: (0.0, 0.0),
            target_position: (0.0, 0.0),
            slide: (0.0, 1.0),
            dirty: true,
        };
        OSD.with(|cell| *cell.borrow_mut() = Some(osd));
    }
    Ok(())
}

pub fn show(info: OsdInfo) {
    with_osd(|osd| osd.show(info));
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_TIMER if wparam.0 == TIMER_FRAME => {
            with_osd(Osd::frame);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn approach(current: f32, target: f32, dt: f32, tau: f32) -> f32 {
    let next = current + (target - current) * (1.0 - (-dt / tau).exp());
    if (target - next).abs() < 0.0005 {
        target
    } else {
        next
    }
}

struct Placement {
    card: (f32, f32),
    scale: f32,
    slide: (f32, f32),
}

fn placement(
    anchor: Option<POINT>,
    card_width: f32,
    card_height: f32,
    scale_hint: f32,
) -> Placement {
    unsafe {
        let monitor = match anchor {
            Some(pt) => MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST),
        };
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi_x, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        let scale = dpi_x as f32 / 96.0;
        let ratio = scale / scale_hint;
        let (w, h) = (card_width * ratio, card_height * ratio);
        let margin = SCREEN_MARGIN * scale;
        let full = info.rcMonitor;
        let work = info.rcWork;
        let (wl, wt, wr, wb) = (
            work.left as f32,
            work.top as f32,
            work.right as f32,
            work.bottom as f32,
        );

        let (x, y, slide) = match anchor {
            Some(pt) => {
                let (px, py) = (pt.x as f32, pt.y as f32);
                if work.bottom < full.bottom {
                    (px - w / 2.0, wb - h - margin, (0.0, 1.0))
                } else if work.top > full.top {
                    (px - w / 2.0, wt + margin, (0.0, -1.0))
                } else if work.left > full.left {
                    (wl + margin, py - h / 2.0, (-1.0, 0.0))
                } else if work.right < full.right {
                    (wr - w - margin, py - h / 2.0, (1.0, 0.0))
                } else {
                    (px - w / 2.0, py - h - margin * 4.0, (0.0, 1.0))
                }
            }
            None => (
                (wl + wr - w) / 2.0,
                wb - h - BOTTOM_OFFSET * scale,
                (0.0, 1.0),
            ),
        };
        Placement {
            card: (
                x.clamp(wl + margin, (wr - w - margin).max(wl)),
                y.clamp(wt + margin, (wb - h - margin).max(wt)),
            ),
            scale,
            slide,
        }
    }
}

impl Osd {
    fn ensure_scale(&mut self, scale: f32) {
        let changed = (scale - self.metrics.scale).abs() > 0.001
            || self.language != i18n::current_index()
            || self.font != fonts::selected_index();
        if !changed && self.surface.is_some() {
            return;
        }
        self.metrics = Metrics::with_width(scale, self.card_base);
        self.language = i18n::current_index();
        self.font = fonts::selected_index();
        self.surface = Surface::new(self.metrics.width, self.metrics.height);
        self.fonts = self
            .surface
            .as_ref()
            .map(|s| Fonts::new(s.dc, &self.metrics));
        self.icon_source = None;
        self.dirty = true;
    }

    fn fit_width(&mut self) {
        let (Some(surface), Some(fonts)) = (self.surface.as_ref(), self.fonts.as_ref()) else {
            return;
        };
        let body = if self.has_level {
            Body::Level {
                volume: 1.0,
                muted: self.muted,
            }
        } else {
            Body::Message(self.message)
        };
        let width =
            render::required_width(surface.dc, fonts, self.metrics.scale, &self.title, &body);
        if (width - self.card_base).abs() < 0.5 {
            return;
        }
        self.card_base = width;
        self.metrics = Metrics::with_width(self.metrics.scale, width);
        self.surface = Surface::new(self.metrics.width, self.metrics.height);
        self.dirty = true;
    }

    fn update_icon(&mut self, icon: Option<Arc<IconImage>>) {
        let same = match (&self.icon_source, &icon) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => self.icon.is_none(),
            _ => false,
        };
        if same {
            return;
        }
        let size = render::icon_pixels(self.metrics.scale);
        self.icon = icon.as_ref().map(|i| resample(i.size, &i.pixels, size));
        self.icon_source = icon;
        self.dirty = true;
    }

    fn show(&mut self, info: OsdInfo) {
        let fresh = self.phase == Phase::Hidden;
        if fresh {
            self.theme = theme::current();
        }
        let hint = self.metrics.scale;
        let place = placement(
            info.anchor,
            self.metrics.card_width as f32,
            self.metrics.card_height as f32,
            hint,
        );
        self.ensure_scale(place.scale);

        let same_app = !fresh && self.title == info.title;
        let (title, icon) = match &info.status {
            Status::NotFound => (i18n::text().not_found.to_string(), None),
            Status::Multiple => (i18n::text().multiple_windows.to_string(), None),
            _ => (info.title, info.icon),
        };
        if title != self.title {
            self.title = title;
            self.dirty = true;
        }
        self.update_icon(icon);
        let badge = match info.status {
            Status::NotFound => Some(GLYPH_NOT_FOUND),
            Status::Multiple => Some(GLYPH_MULTIPLE),
            _ => None,
        };
        if badge != self.badge {
            self.badge = badge;
            self.dirty = true;
        }

        match info.status {
            Status::Level {
                volume,
                previous,
                muted,
            } => {
                if !same_app || !self.has_level {
                    self.shown_volume = previous;
                }
                if (volume - self.target_volume).abs() > 0.0001 || muted != self.muted || !same_app
                {
                    self.pulse = 1.0;
                }
                self.has_level = true;
                self.target_volume = volume;
                self.muted = muted;
            }
            Status::NoAudio => {
                self.has_level = false;
                self.message = i18n::text().no_audio;
            }
            Status::NotFound => {
                self.has_level = false;
                self.message = i18n::text().not_found_hint;
            }
            Status::Multiple => {
                self.has_level = false;
                self.message = i18n::text().multiple_windows_hint;
            }
        }

        self.fit_width();
        let place = placement(
            info.anchor,
            self.metrics.card_width as f32,
            self.metrics.card_height as f32,
            self.metrics.scale,
        );
        let target = (
            place.card.0 - self.metrics.margin_x as f32,
            place.card.1 - self.metrics.margin_top as f32,
        );
        self.target_position = target;
        if fresh {
            self.position = target;
            self.slide = place.slide;
            self.progress = 0.0;
            self.last_frame = Instant::now();
        }
        if matches!(self.phase, Phase::Hidden | Phase::Hiding) {
            self.phase = Phase::Showing;
        }
        self.last_update = Instant::now();
        self.dirty = true;
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_FRAME, FRAME_MS, None);
        }
        self.frame();
        if fresh {
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }

    fn hide(&mut self) {
        self.phase = Phase::Hidden;
        self.progress = 0.0;
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_FRAME);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    fn frame(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;

        match self.phase {
            Phase::Hidden => {
                self.hide();
                return;
            }
            Phase::Showing => {
                self.progress += dt / APPEAR_SECONDS;
                if self.progress >= 1.0 {
                    self.progress = 1.0;
                    self.phase = Phase::Holding;
                }
            }
            Phase::Holding => {
                if self.last_update.elapsed().as_millis() as u32 >= settings::osd_ms() {
                    self.phase = Phase::Hiding;
                }
            }
            Phase::Hiding => {
                self.progress -= dt / HIDE_SECONDS;
                if self.progress <= 0.0 {
                    self.hide();
                    return;
                }
            }
        }

        self.shown_volume = approach(self.shown_volume, self.target_volume, dt, VALUE_TAU);
        self.position.0 = approach(self.position.0, self.target_position.0, dt, MOVE_TAU);
        self.position.1 = approach(self.position.1, self.target_position.1, dt, MOVE_TAU);
        let pulsing = self.pulse > 0.0;
        self.pulse *= (-dt / PULSE_TAU).exp();
        if self.pulse < 0.01 {
            self.pulse = 0.0;
        }

        let volume_moved = (self.shown_volume - self.rendered_volume).abs() > 0.0001;
        if self.dirty || volume_moved || pulsing {
            self.render();
        }
        self.present();
    }

    fn render(&mut self) {
        let (Some(surface), Some(fonts)) = (self.surface.as_mut(), self.fonts.as_ref()) else {
            return;
        };
        let body = if self.has_level {
            Body::Level {
                volume: self.shown_volume,
                muted: self.muted,
            }
        } else {
            Body::Message(self.message)
        };
        let scene = Scene {
            title: &self.title,
            body,
            icon: self.icon.as_ref(),
            badge: self.badge,
            theme: &self.theme,
            pulse: self.pulse,
        };
        render::draw(surface, &self.metrics, fonts, &scene);
        self.rendered_volume = self.shown_volume;
        self.dirty = false;
    }

    fn present(&self) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let eased = ease_out_cubic(self.progress);
        let offset = (1.0 - eased) * SLIDE_DISTANCE * self.metrics.scale;
        let position = POINT {
            x: (self.position.0 + self.slide.0 * offset).round() as i32,
            y: (self.position.1 + self.slide.1 * offset).round() as i32,
        };
        let size = SIZE {
            cx: surface.width,
            cy: surface.height,
        };
        let source = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (eased * 255.0).round() as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let _ = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&position),
                Some(&size),
                Some(surface.dc),
                Some(&source),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }
}
