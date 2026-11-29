use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{
    GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    FindWindowW, GetCursorPos, GetMessageW, GetWindowThreadProcessId, MessageBoxW, PostMessageW,
    PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetTimer, ShowWindow,
    TranslateMessage, MB_ICONERROR, MB_ICONWARNING, MB_OK, MSG, SW_HIDE, WINDOW_EX_STYLE, WM_APP,
    WM_CONTEXTMENU, WM_DESTROY, WM_HOTKEY, WM_LBUTTONUP, WM_RBUTTONUP, WM_TIMER, WNDCLASSW,
    WS_OVERLAPPED,
};

use crate::audio::worker::{self, Action, Command, Source};
use crate::config::{self, Config};
use crate::i18n;
use crate::input::{hook, hotkey};
use crate::settings;
use crate::system::{startup, target};
use crate::ui::fonts;
use crate::ui::osd::{self, OsdInfo};
use crate::ui::settings as settings_window;
use crate::ui::tray::{self, MenuCommand};
use crate::update;

pub const WM_APP_OSD: u32 = WM_APP + 1;
pub const WM_APP_TRAY: u32 = WM_APP + 2;
pub const WM_APP_MASK: u32 = WM_APP + 3;
pub const WM_APP_SETTINGS: u32 = WM_APP + 4;
pub const WM_APP_UPDATE: u32 = WM_APP + 5;

const CLASS_NAME: PCWSTR = w!("OhVolumeMixerMain");
const MUTEX_NAME: PCWSTR = w!("Local\\OhVolumeMixer.SingleInstance");
const APP_TITLE: PCWSTR = w!("OhVolumeMixer");

const HOTKEY_IDS: [i32; 3] = [1, 2, 3];
const TIMER_REHOOK: usize = 1;
const REHOOK_MS: u32 = 10_000;

static MAIN_WINDOW: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, Default)]
pub struct ApplyReport {
    pub hotkey_errors: [bool; 3],
}

fn main_window() -> HWND {
    HWND(MAIN_WINDOW.load(Ordering::SeqCst) as *mut _)
}

pub fn post(msg: u32, lparam: isize) -> bool {
    let hwnd = main_window();
    !hwnd.is_invalid()
        && unsafe { PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(lparam)) }.is_ok()
}

pub fn post_boxed<T>(msg: u32, value: Box<T>) {
    let raw = Box::into_raw(value);
    if !post(msg, raw as isize) {
        drop(unsafe { Box::from_raw(raw) });
    }
}

pub fn message_box(text: &str, error: bool) {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let icon = if error { MB_ICONERROR } else { MB_ICONWARNING };
    unsafe {
        MessageBoxW(None, PCWSTR(wide.as_ptr()), APP_TITLE, MB_OK | icon);
    }
}

pub fn fatal(text: &str) {
    message_box(text, true);
}

fn hotkey_texts(cfg: &Config) -> [&str; 3] {
    [&cfg.hotkey_up, &cfg.hotkey_down, &cfg.hotkey_mute]
}

pub fn suspend_hotkeys() {
    let hwnd = main_window();
    for id in HOTKEY_IDS {
        unsafe {
            let _ = UnregisterHotKey(Some(hwnd), id);
        }
    }
}

pub fn apply(cfg: &Config) -> ApplyReport {
    settings::apply(cfg);
    suspend_hotkeys();
    let hwnd = main_window();
    let mut report = ApplyReport::default();
    for (index, text) in hotkey_texts(cfg).into_iter().enumerate() {
        if text.trim().is_empty() {
            continue;
        }
        let registered = hotkey::parse(text)
            .map(|hk| {
                unsafe { RegisterHotKey(Some(hwnd), HOTKEY_IDS[index], hk.modifiers, hk.vk) }
                    .is_ok()
            })
            .unwrap_or(false);
        report.hotkey_errors[index] = !registered;
    }
    report
}

pub fn quit() {
    unsafe {
        let _ = DestroyWindow(main_window());
    }
}

fn cursor_source() -> Source {
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    if target::is_taskbar_point(pt) {
        Source::Taskbar(pt)
    } else {
        Source::Foreground
    }
}

fn on_hotkey(id: i32) {
    let action = match HOTKEY_IDS.iter().position(|&h| h == id) {
        Some(0) => Action::Adjust(settings::step()),
        Some(1) => Action::Adjust(-settings::step()),
        Some(2) => Action::ToggleMute,
        _ => return,
    };
    worker::send(Command {
        source: cursor_source(),
        action,
    });
}

fn on_tray(hwnd: HWND, event: u32) {
    if event == WM_LBUTTONUP {
        settings_window::open();
        return;
    }
    if event != WM_RBUTTONUP && event != WM_CONTEXTMENU {
        return;
    }
    match tray::show_menu(hwnd, startup::is_enabled()) {
        Some(MenuCommand::Settings) => settings_window::open(),
        Some(MenuCommand::ToggleStartup) => {
            if !startup::set_enabled(!startup::is_enabled()) {
                message_box(i18n::text().startup_failed, false);
            }
            settings_window::refresh();
        }
        Some(MenuCommand::Exit) => quit(),
        None => {}
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY => on_hotkey(wparam.0 as i32),
        WM_TIMER if wparam.0 == TIMER_REHOOK => hook::reinstall(),
        WM_APP_TRAY => on_tray(hwnd, (lparam.0 & 0xFFFF) as u32),
        WM_APP_OSD => osd::show(*Box::from_raw(lparam.0 as *mut OsdInfo)),
        WM_APP_MASK => hook::send_menu_mask(),
        WM_APP_SETTINGS => settings_window::open(),
        WM_APP_UPDATE => {
            let version = *Box::from_raw(lparam.0 as *mut String);
            tray::notify(hwnd, &i18n::text().updating.replace("{version}", &version));
        }
        WM_DESTROY => {
            settings_window::close();
            hook::uninstall();
            tray::remove(hwnd);
            PostQuitMessage(0);
        }
        _ if msg != 0 && msg == TASKBAR_CREATED.load(Ordering::SeqCst) => tray::add(hwnd),
        _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
    }
    LRESULT(0)
}

fn startup_warnings(cfg: &Config, load_error: Option<String>, report: ApplyReport) {
    let text = i18n::text();
    let mut problems = Vec::new();
    if let Some(e) = load_error {
        problems.push(format!("{}\n{e}", text.config_invalid));
    }
    for (index, failed) in report.hotkey_errors.iter().enumerate() {
        if *failed {
            let shown = hotkey::display(hotkey_texts(cfg)[index]);
            problems.push(format!("{shown}: {}", text.in_use));
        }
    }
    if !problems.is_empty() {
        message_box(&problems.join("\n"), false);
    }
}

pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        fonts::load_embedded();
        let (cfg, load_error) = match config::load() {
            Ok(cfg) => (cfg, None),
            Err(e) => (Config::default(), Some(e)),
        };
        settings::apply(&cfg);

        let _mutex = CreateMutexW(None, true, MUTEX_NAME)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(existing) = FindWindowW(CLASS_NAME, None) {
                let mut pid = 0;
                GetWindowThreadProcessId(existing, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let _ = PostMessageW(Some(existing), WM_APP_SETTINGS, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_NAME,
            APP_TITLE,
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        MAIN_WINDOW.store(hwnd.0 as isize, Ordering::SeqCst);
        let _ = ShowWindow(hwnd, SW_HIDE);
        TASKBAR_CREATED.store(
            RegisterWindowMessageW(w!("TaskbarCreated")),
            Ordering::SeqCst,
        );

        osd::create(instance)?;
        settings_window::register(instance);
        tray::add(hwnd);
        let report = apply(&cfg);
        worker::start();
        update::start();
        hook::install()?;
        SetTimer(Some(hwnd), TIMER_REHOOK, REHOOK_MS, None);
        startup_warnings(&cfg, load_error, report);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
