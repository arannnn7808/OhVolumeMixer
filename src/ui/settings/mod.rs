mod view;
mod widgets;

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Instant;

use windows::core::{w, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK,
    VK_DELETE, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, KillTimer, LoadCursorW,
    LoadIconW, RegisterClassW, SetForegroundWindow, SetTimer, SetWindowPos, SetWindowTextW,
    ShowWindow, CS_HREDRAW, CS_VREDRAW, IDC_ARROW, SWP_NOACTIVATE, SWP_NOZORDER, SW_RESTORE,
    SW_SHOW, WA_INACTIVE, WINDOW_EX_STYLE, WM_ACTIVATE, WM_CHAR, WM_CLOSE, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_PAINT, WM_SETTINGCHANGE, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
    WNDCLASSW, WS_CAPTION, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};

use view::{
    DropdownKind, Frame, Hit, Preview, Section, SliderId, ToggleId, UiFonts, HEIGHT, WIDTH,
};

use crate::app::{self, ApplyReport};
use crate::config::{self, Config, OSD_RANGE, STEP_RANGE};
use crate::i18n::{self, LANGUAGES};
use crate::input::hotkey;
use crate::settings as live;
use crate::system::startup;
use crate::ui::canvas::Surface;
use crate::ui::fonts::{self, CHOICES};
use crate::ui::icon;
use crate::ui::theme::{self, Theme, ThemeId};

const CLASS_NAME: PCWSTR = w!("OhVolumeMixerSettings");
const TIMER_FRAME: usize = 1;
const APP_ICON_ID: usize = 1;
const WM_MOUSELEAVE: u32 = 0x02A3;
const FRAME_MS: u32 = 15;
const NAV_TAU: f32 = 0.06;
const TOGGLE_TAU: f32 = 0.05;
const PREVIEW_TAU: f32 = 0.10;
const PULSE_TAU: f32 = 0.18;
const SECTION_SECONDS: f32 = 0.18;
const PREVIEW_LEVELS: [f32; 5] = [0.72, 0.38, 0.9, 0.55, 0.24];
const DWMWA_USE_IMMERSIVE_DARK_MODE: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(20);
const DWMWA_CAPTION_COLOR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(35);
const DWMWA_TEXT_COLOR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(36);

static INSTANCE: AtomicIsize = AtomicIsize::new(0);

pub(super) struct Settings {
    hwnd: HWND,
    cfg: Config,
    report: ApplyReport,
    section: Section,
    section_t: f32,
    scale: f32,
    theme: Theme,
    language: usize,
    surface: Option<Surface>,
    fonts: Option<UiFonts>,
    preview: Option<Preview>,
    frame: Frame,
    hover: Option<Hit>,
    capture: Option<usize>,
    capture_mask: u32,
    dropdown: Option<DropdownKind>,
    font: usize,
    dropdown_scroll: usize,
    drag: Option<SliderId>,
    nav_position: f32,
    toggles: [f32; 3],
    startup: bool,
    preview_volume: f32,
    preview_target: f32,
    preview_pulse: f32,
    preview_cycle: usize,
    last_frame: Instant,
    tracking: bool,
    animating: bool,
}

thread_local! {
    static STATE: RefCell<Option<Settings>> = const { RefCell::new(None) };
}

fn with_state<R>(f: impl FnOnce(&mut Settings) -> R) -> Option<R> {
    STATE.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}

fn approach(current: f32, target: f32, dt: f32, tau: f32) -> f32 {
    let next = current + (target - current) * (1.0 - (-dt / tau).exp());
    if (target - next).abs() < 0.001 {
        target
    } else {
        next
    }
}

fn colorref(rgb: [f32; 3]) -> COLORREF {
    crate::ui::canvas::colorref(rgb)
}

fn window_title() -> HSTRING {
    HSTRING::from(format!("{} · OhVolumeMixer", i18n::text().settings))
}

pub fn register(instance: HINSTANCE) {
    INSTANCE.store(instance.0 as isize, Ordering::SeqCst);
    unsafe {
        let class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: CLASS_NAME,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: LoadIconW(Some(instance), PCWSTR(APP_ICON_ID as *const u16))
                .unwrap_or_else(|_| icon::build(32, Some(theme::current().accent))),
            ..Default::default()
        };
        RegisterClassW(&class);
    }
}

pub fn open() {
    if let Some(hwnd) = with_state(|s| s.hwnd) {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
        return;
    }
    unsafe {
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let (mut dpi, mut dpi_y) = (96u32, 96u32);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        let scale = dpi as f32 / 96.0;
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: (WIDTH * scale).round() as i32,
            bottom: (HEIGHT * scale).round() as i32,
        };
        let _ = AdjustWindowRectExForDpi(&mut rect, style, false, WINDOW_EX_STYLE(0), dpi);
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let work = info.rcWork;
        let x = work.left + (work.right - work.left - width) / 2;
        let y = work.top + (work.bottom - work.top - height) / 2;
        let instance = HINSTANCE(INSTANCE.load(Ordering::SeqCst) as *mut _);
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_NAME,
            &window_title(),
            style,
            x,
            y,
            width,
            height,
            None,
            None,
            Some(instance),
            None,
        ) else {
            return;
        };

        let cfg = live::current();
        let theme = theme::current();
        let startup = startup::is_enabled();
        let section_index = 0.0;
        let state = Settings {
            hwnd,
            report: app::apply(&cfg),
            toggles: [startup, cfg.wheel_enabled, cfg.auto_update]
                .map(|on| if on { 1.0 } else { 0.0 }),
            cfg,
            section: Section::General,
            section_t: 1.0,
            scale,
            theme,
            language: i18n::current_index(),
            surface: None,
            fonts: None,
            preview: None,
            frame: Frame::default(),
            hover: None,
            capture: None,
            capture_mask: 0,
            dropdown: None,
            font: fonts::selected_index(),
            dropdown_scroll: 0,
            drag: None,
            nav_position: section_index,
            startup,
            preview_volume: PREVIEW_LEVELS[0],
            preview_target: PREVIEW_LEVELS[0],
            preview_pulse: 0.0,
            preview_cycle: 0,
            last_frame: Instant::now(),
            tracking: false,
            animating: false,
        };
        apply_frame_colors(hwnd, &state.theme);
        STATE.with(|cell| *cell.borrow_mut() = Some(state));
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

pub fn close() {
    if let Some(hwnd) = with_state(|s| s.hwnd) {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

pub fn refresh() {
    with_state(|s| {
        s.startup = startup::is_enabled();
        s.kick();
    });
}

fn apply_frame_colors(hwnd: HWND, theme: &Theme) {
    unsafe {
        let dark = BOOL::from(!theme.light);
        let caption = colorref(theme.window);
        let text = colorref(theme.text);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as _,
            4,
        );
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, &caption as *const _ as _, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_TEXT_COLOR, &text as *const _ as _, 4);
    }
}

fn point(lparam: LPARAM) -> (f32, f32) {
    let x = (lparam.0 & 0xFFFF) as u16 as i16 as f32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as f32;
    (x + 0.5, y + 0.5)
}

impl Settings {
    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn kick(&mut self) {
        self.invalidate();
        if !self.animating {
            self.animating = true;
            self.last_frame = Instant::now();
            unsafe {
                SetTimer(Some(self.hwnd), TIMER_FRAME, FRAME_MS, None);
            }
        }
    }

    fn toggle_targets(&self) -> [bool; 3] {
        [self.startup, self.cfg.wheel_enabled, self.cfg.auto_update]
    }

    fn ensure_resources(&mut self) {
        let width = (WIDTH * self.scale).round() as i32;
        let height = (HEIGHT * self.scale).round() as i32;
        let resized = self
            .surface
            .as_ref()
            .is_none_or(|s| s.width != width || s.height != height);
        if resized {
            self.surface = Surface::new(width, height);
            self.fonts = None;
            self.preview = None;
        }
        if self.fonts.is_none() {
            self.fonts = self
                .surface
                .as_ref()
                .map(|s| UiFonts::new(s.dc, self.scale));
        }
        if self.preview.is_none() && self.section == Section::Appearance {
            self.preview = Preview::new(self.scale, &self.theme);
        }
    }

    fn paint(&mut self) {
        self.ensure_resources();
        let (Some(mut surface), Some(fonts)) = (self.surface.take(), self.fonts.take()) else {
            return;
        };
        let mut preview = self.preview.take();
        self.frame = view::draw(self, &mut surface, &fonts, preview.as_mut());
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(self.hwnd, &mut ps);
            let _ = BitBlt(
                hdc,
                0,
                0,
                surface.width,
                surface.height,
                Some(surface.dc),
                0,
                0,
                SRCCOPY,
            );
            let _ = EndPaint(self.hwnd, &ps);
        }
        self.surface = Some(surface);
        self.fonts = Some(fonts);
        self.preview = preview;
    }

    fn animate(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;

        self.nav_position = approach(self.nav_position, self.section.index() as f32, dt, NAV_TAU);
        let toggle_targets = self.toggle_targets();
        for (value, on) in self.toggles.iter_mut().zip(toggle_targets) {
            *value = approach(*value, if on { 1.0 } else { 0.0 }, dt, TOGGLE_TAU);
        }
        self.section_t = (self.section_t + dt / SECTION_SECONDS).min(1.0);
        self.preview_volume = approach(self.preview_volume, self.preview_target, dt, PREVIEW_TAU);
        self.preview_pulse *= (-dt / PULSE_TAU).exp();
        if self.preview_pulse < 0.01 {
            self.preview_pulse = 0.0;
        }

        let settled = self.nav_position == self.section.index() as f32
            && self
                .toggles
                .iter()
                .zip(self.toggle_targets())
                .all(|(value, on)| *value == if on { 1.0 } else { 0.0 })
            && self.section_t >= 1.0
            && self.preview_volume == self.preview_target
            && self.preview_pulse == 0.0;
        if settled {
            self.animating = false;
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_FRAME);
            }
        }
        self.invalidate();
    }

    fn hit_test(&self, x: f32, y: f32) -> Option<Hit> {
        if self.dropdown.is_some() {
            let list = self.frame.dropdown?;
            if !list.contains(x, y, 0.0) {
                return None;
            }
            return self
                .frame
                .hits
                .iter()
                .rev()
                .find(|(h, r)| matches!(h, Hit::Item(_)) && r.contains(x, y, 0.0))
                .map(|(h, _)| *h);
        }
        self.frame
            .hits
            .iter()
            .rev()
            .find(|(_, r)| r.contains(x, y, 0.0))
            .map(|(h, _)| *h)
    }

    fn commit(&mut self) {
        config::save(&self.cfg);
        self.report = app::apply(&self.cfg);
        if self.font != fonts::selected_index() {
            self.font = fonts::selected_index();
            self.fonts = None;
        }
        if self.language != i18n::current_index() {
            self.language = i18n::current_index();
            self.fonts = None;
            self.preview = None;
            unsafe {
                let _ = SetWindowTextW(self.hwnd, &window_title());
            }
        }
        let theme = theme::current();
        self.theme = theme;
        self.preview = None;
        apply_frame_colors(self.hwnd, &self.theme);
        self.kick();
    }

    fn bump_preview(&mut self) {
        self.preview_cycle = (self.preview_cycle + 1) % PREVIEW_LEVELS.len();
        self.preview_target = PREVIEW_LEVELS[self.preview_cycle];
        self.preview_pulse = 1.0;
    }

    fn set_section(&mut self, section: Section) {
        if self.section == section {
            return;
        }
        self.section = section;
        self.section_t = 0.0;
        if section == Section::Appearance {
            self.bump_preview();
        }
        self.kick();
    }

    fn slider_value(&mut self, id: SliderId, x: f32) {
        let Some(track) = self.frame.tracks[id as usize] else {
            return;
        };
        let t = ((x - track.left) / track.width()).clamp(0.0, 1.0);
        match id {
            SliderId::Step => {
                let span = (STEP_RANGE.1 - STEP_RANGE.0) as f32;
                self.cfg.step = STEP_RANGE.0 + (t * span).round() as u32;
            }
            SliderId::Duration => {
                let span = (OSD_RANGE.1 - OSD_RANGE.0) as f32;
                let raw = OSD_RANGE.0 as f32 + t * span;
                self.cfg.osd_ms = ((raw / 100.0).round() * 100.0) as u32;
            }
        }
        live::apply(&self.cfg);
        self.invalidate();
    }

    fn begin_capture(&mut self, index: usize) {
        self.capture = Some(index);
        self.capture_mask = 0;
        app::suspend_hotkeys();
        unsafe {
            let _ = SetFocus(Some(self.hwnd));
        }
        self.invalidate();
    }

    fn end_capture(&mut self, result: Option<String>) {
        let Some(index) = self.capture.take() else {
            return;
        };
        self.capture_mask = 0;
        if let Some(text) = result {
            let slot = match index {
                0 => &mut self.cfg.hotkey_up,
                1 => &mut self.cfg.hotkey_down,
                _ => &mut self.cfg.hotkey_mute,
            };
            *slot = text;
            self.commit();
        } else {
            self.report = app::apply(&self.cfg);
            self.invalidate();
        }
    }

    fn on_key(&mut self, vk: u32, down: bool) -> bool {
        if self.capture.is_none() {
            if down && vk == VK_ESCAPE.0 as u32 && self.dropdown.is_some() {
                self.dropdown = None;
                self.invalidate();
                return true;
            }
            return false;
        }
        let mask = hotkey::held_modifiers();
        if !down || hotkey::is_modifier_key(vk) {
            self.capture_mask = mask;
            self.invalidate();
            return true;
        }
        if mask == 0 && vk == VK_ESCAPE.0 as u32 {
            self.end_capture(None);
        } else if mask == 0 && (vk == VK_BACK.0 as u32 || vk == VK_DELETE.0 as u32) {
            self.end_capture(Some(String::new()));
        } else if mask != 0 || (0x70..=0x87).contains(&vk) {
            if let Some(text) = hotkey::format(mask, vk) {
                self.end_capture(Some(text));
            }
        }
        true
    }

    fn on_click(&mut self, x: f32, y: f32) {
        unsafe {
            let _ = SetFocus(Some(self.hwnd));
        }
        if self.capture.is_some() {
            self.end_capture(None);
        }
        if let Some(kind) = self.dropdown {
            let picked = self.hit_test(x, y);
            self.dropdown = None;
            if let Some(Hit::Item(index)) = picked {
                match kind {
                    DropdownKind::Language => {
                        self.cfg.language = if index == 0 {
                            i18n::AUTO.to_string()
                        } else {
                            LANGUAGES[index - 1].code.to_string()
                        };
                    }
                    DropdownKind::Font => {
                        self.cfg.font = CHOICES[index].key.to_string();
                        self.bump_preview();
                    }
                }
                self.commit();
            }
            self.invalidate();
            return;
        }
        match self.hit_test(x, y) {
            Some(Hit::Nav(section)) => self.set_section(section),
            Some(Hit::Language) => self.open_dropdown(DropdownKind::Language),
            Some(Hit::Font) => self.open_dropdown(DropdownKind::Font),
            Some(Hit::Toggle(ToggleId::Startup)) => {
                startup::set_enabled(!self.startup);
                self.startup = startup::is_enabled();
                self.kick();
            }
            Some(Hit::Toggle(ToggleId::Wheel)) => {
                self.cfg.wheel_enabled = !self.cfg.wheel_enabled;
                self.commit();
            }
            Some(Hit::Toggle(ToggleId::AutoUpdate)) => {
                self.cfg.auto_update = !self.cfg.auto_update;
                self.commit();
            }
            Some(Hit::Slider(id)) => {
                self.drag = Some(id);
                unsafe {
                    SetCapture(self.hwnd);
                }
                self.slider_value(id, x);
            }
            Some(Hit::Hotkey(index)) => self.begin_capture(index),
            Some(Hit::Theme(index)) => {
                self.cfg.theme = theme::ALL[index].key().to_string();
                self.commit();
                self.bump_preview();
                self.kick();
            }
            Some(Hit::Item(_)) | None => {}
        }
    }

    fn on_move(&mut self, x: f32, y: f32) {
        if !self.tracking {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                let _ = TrackMouseEvent(&mut tme);
            }
            self.tracking = true;
        }
        if let Some(id) = self.drag {
            self.slider_value(id, x);
            return;
        }
        let hover = self.hit_test(x, y);
        if hover != self.hover {
            self.hover = hover;
            self.invalidate();
        }
    }

    fn on_release(&mut self) {
        if self.drag.take().is_some() {
            unsafe {
                let _ = ReleaseCapture();
            }
            self.commit();
        }
    }

    fn open_dropdown(&mut self, kind: DropdownKind) {
        self.dropdown = Some(kind);
        self.dropdown_scroll = view::dropdown_selected(self, kind).saturating_sub(3);
        self.invalidate();
    }

    fn on_wheel(&mut self, delta: i16) {
        let Some(kind) = self.dropdown else {
            return;
        };
        let count = view::dropdown_count(kind);
        let max = count.saturating_sub(self.frame.dropdown_visible);
        let step = (-(delta as f32) / 120.0 * 3.0).round() as i32;
        self.dropdown_scroll = (self.dropdown_scroll as i32 + step).clamp(0, max as i32) as usize;
        self.invalidate();
    }

    fn on_dpi(&mut self, dpi: u32, suggested: &RECT) {
        self.scale = dpi as f32 / 96.0;
        self.surface = None;
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        self.invalidate();
    }

    fn on_deactivate(&mut self) {
        if self.capture.is_some() {
            self.end_capture(None);
        }
        if self.dropdown.take().is_some() {
            self.invalidate();
        }
    }

    fn on_theme_changed(&mut self) {
        if theme::selected() == ThemeId::System {
            self.theme = theme::current();
            self.preview = None;
            apply_frame_colors(self.hwnd, &self.theme);
            self.invalidate();
        }
    }

    fn on_destroy(&mut self) {
        if self.capture.is_some() {
            self.capture = None;
            app::apply(&self.cfg);
        }
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_FRAME);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let handled = match msg {
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            Some(LRESULT(0))
        }
        WM_DESTROY => {
            with_state(Settings::on_destroy);
            STATE.with(|cell| {
                if let Ok(mut slot) = cell.try_borrow_mut() {
                    *slot = None;
                }
            });
            Some(LRESULT(0))
        }
        WM_ERASEBKGND => Some(LRESULT(1)),
        WM_PAINT => with_state(|s| {
            s.paint();
            LRESULT(0)
        }),
        WM_TIMER if wparam.0 == TIMER_FRAME => with_state(|s| {
            s.animate();
            LRESULT(0)
        }),
        WM_LBUTTONDOWN => with_state(|s| {
            let (x, y) = point(lparam);
            s.on_click(x, y);
            LRESULT(0)
        }),
        WM_LBUTTONUP => with_state(|s| {
            s.on_release();
            LRESULT(0)
        }),
        WM_MOUSEMOVE => with_state(|s| {
            let (x, y) = point(lparam);
            s.on_move(x, y);
            LRESULT(0)
        }),
        WM_MOUSELEAVE => with_state(|s| {
            s.tracking = false;
            if s.hover.take().is_some() {
                s.invalidate();
            }
            LRESULT(0)
        }),
        WM_MOUSEWHEEL => with_state(|s| {
            s.on_wheel(((wparam.0 >> 16) & 0xFFFF) as u16 as i16);
            LRESULT(0)
        }),
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
            let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            with_state(|s| s.on_key(wparam.0 as u32, down))
                .filter(|handled| *handled)
                .map(|_| LRESULT(0))
        }
        WM_CHAR | WM_SYSCHAR => with_state(|s| s.capture.is_some())
            .filter(|capturing| *capturing)
            .map(|_| LRESULT(0)),
        WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE => {
            with_state(Settings::on_deactivate);
            None
        }
        WM_SETTINGCHANGE => {
            with_state(Settings::on_theme_changed);
            None
        }
        WM_DPICHANGED => with_state(|s| {
            let dpi = (wparam.0 & 0xFFFF) as u32;
            let suggested = *(lparam.0 as *const RECT);
            s.on_dpi(dpi, &suggested);
            LRESULT(0)
        }),
        _ => None,
    };
    handled.unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
}
