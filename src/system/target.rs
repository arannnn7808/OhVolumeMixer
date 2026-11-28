use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindow,
    GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsIconic, IsWindowVisible,
    WindowFromPoint, GA_ROOT, GWL_EXSTYLE, GW_OWNER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};

use super::process;

const MIN_VISIBLE: i32 = 60;
const VISIBILITY_GRID: i32 = 5;

#[derive(Clone, Debug)]
pub struct Target {
    pub pid: u32,
    pub exe: Option<String>,
    pub name: String,
    pub app_id: Option<String>,
}

impl Target {
    pub fn from_pid(pid: u32) -> Option<Self> {
        if pid == 0 {
            return None;
        }
        let exe = process::exe_path(pid);
        let name = exe
            .as_deref()
            .map(process::display_name)
            .unwrap_or_else(|| format!("PID {pid}"));
        Some(Self {
            pid,
            exe,
            name,
            app_id: process_app_id(pid),
        })
    }

    pub fn from_exe(path: String) -> Self {
        Self {
            pid: 0,
            name: process::display_name(&path),
            exe: Some(path),
            app_id: None,
        }
    }

    pub fn with_app_id(mut self, app_id: Option<String>) -> Self {
        if app_id.is_some() {
            self.app_id = app_id;
        }
        self
    }

    pub fn cache_key(&self) -> String {
        self.app_id
            .clone()
            .or_else(|| self.exe.clone())
            .unwrap_or_else(|| self.name.clone())
    }

    pub fn exe_name(&self) -> Option<String> {
        self.exe.as_deref().map(process::file_name)
    }
}

pub fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

pub fn window_title(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let copied = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..copied.max(0) as usize])
    }
}

const SHELL_CLASSES: [&str; 5] = [
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Progman",
    "WorkerW",
    "NotifyIconOverflowWindow",
];

pub fn is_taskbar_point(pt: POINT) -> bool {
    unsafe {
        let hwnd = WindowFromPoint(pt);
        if hwnd.is_invalid() {
            return false;
        }
        let root = GetAncestor(hwnd, GA_ROOT);
        matches!(
            class_name(root).as_str(),
            "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        )
    }
}

pub enum Resolution {
    Found(Target),
    Multiple,
    Missing,
}

impl From<Option<Target>> for Resolution {
    fn from(target: Option<Target>) -> Self {
        target.map(Resolution::Found).unwrap_or(Resolution::Missing)
    }
}

fn target_of(hwnd: HWND, pid: u32) -> Option<Target> {
    Target::from_pid(pid).map(|t| t.with_app_id(window_app_id(hwnd)))
}

pub fn foreground() -> Resolution {
    let own = std::process::id();
    unsafe {
        let hwnd = GetForegroundWindow();
        if !hwnd.is_invalid() && !SHELL_CLASSES.contains(&class_name(hwnd).as_str()) {
            let pid = process::real_window_pid(hwnd);
            if pid != own {
                if let Some(target) = target_of(hwnd, pid) {
                    return Resolution::Found(target);
                }
            }
        }
    }
    visible_app()
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4).is_ok()
            && cloaked != 0
    }
}

fn shows_on(hwnd: HWND, area: RECT) -> bool {
    let mut rect = RECT::default();
    unsafe {
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return false;
        }
    }
    let left = rect.left.max(area.left);
    let top = rect.top.max(area.top);
    let right = rect.right.min(area.right);
    let bottom = rect.bottom.min(area.bottom);
    let (width, height) = (right - left, bottom - top);
    if width < MIN_VISIBLE || height < MIN_VISIBLE {
        return false;
    }
    (1..=VISIBILITY_GRID).any(|gx| {
        (1..=VISIBILITY_GRID).any(|gy| {
            let pt = POINT {
                x: left + width * gx / (VISIBILITY_GRID + 1),
                y: top + height * gy / (VISIBILITY_GRID + 1),
            };
            unsafe { GetAncestor(WindowFromPoint(pt), GA_ROOT) == hwnd }
        })
    })
}

fn visible_app() -> Resolution {
    let own = std::process::id();
    let area = unsafe {
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        info.rcWork
    };

    let mut apps: Vec<(u32, HWND)> = Vec::new();
    for window in app_windows() {
        let hwnd = window.hwnd;
        let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
        let skip = unsafe { IsIconic(hwnd).as_bool() }
            || ex_style & (WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0) != 0
            || SHELL_CLASSES.contains(&class_name(hwnd).as_str())
            || is_cloaked(hwnd);
        if skip {
            continue;
        }
        let pid = process::real_window_pid(hwnd);
        if pid == 0 || pid == own || apps.iter().any(|(p, _)| *p == pid) {
            continue;
        }
        if shows_on(hwnd, area) {
            apps.push((pid, hwnd));
        }
    }

    match apps.as_slice() {
        [] => Resolution::Missing,
        [(pid, hwnd)] => target_of(*hwnd, *pid).into(),
        _ => Resolution::Multiple,
    }
}

pub fn window_app_id(hwnd: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let pwstr = PropVariantToStringAlloc(&value).ok()?;
        let text = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0 as *const _));
        text.filter(|s| !s.is_empty())
    }
}

pub fn process_app_id(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let err = GetApplicationUserModelId(handle, &mut len, Some(PWSTR(buf.as_mut_ptr())));
        let _ = CloseHandle(handle);
        if err.is_err() || len == 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(len as usize);
        Some(String::from_utf16_lossy(&buf[..end]))
    }
}

pub struct AppWindow {
    pub hwnd: HWND,
    pub title: String,
}

unsafe extern "system" fn collect_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<AppWindow>);
    let visible = IsWindowVisible(hwnd).as_bool();
    let tool = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
    let owned = GetWindow(hwnd, GW_OWNER)
        .map(|o| !o.is_invalid())
        .unwrap_or(false);
    if visible && !tool && !owned {
        let title = window_title(hwnd);
        if !title.is_empty() {
            list.push(AppWindow { hwnd, title });
        }
    }
    BOOL(1)
}

pub fn app_windows() -> Vec<AppWindow> {
    let mut list = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect_window), LPARAM(&mut list as *mut _ as isize));
    }
    list
}
