use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, GetSystemMetrics, SetForegroundWindow,
    SetMenuDefaultItem, TrackPopupMenu, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING,
    SM_CXSMICON, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
};

use super::icon;
use crate::app;
use crate::i18n;

const ICON_ID: u32 = 1;
const TOOLTIP: &str = "OhVolumeMixer";
const HEADER_ID: usize = 1;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MenuCommand {
    Settings = 2,
    ToggleStartup = 3,
    Exit = 4,
}

impl MenuCommand {
    fn from_id(id: i32) -> Option<Self> {
        [Self::Settings, Self::ToggleStartup, Self::Exit]
            .into_iter()
            .find(|c| *c as i32 == id)
    }
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        ..Default::default()
    }
}

pub fn add(hwnd: HWND) {
    let mut nid = data(hwnd);
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = app::WM_APP_TRAY;
    nid.hIcon = icon::build(unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16), None);
    for (slot, ch) in nid.szTip.iter_mut().zip(TOOLTIP.encode_utf16()) {
        *slot = ch;
    }
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

pub fn remove(hwnd: HWND) {
    let nid = data(hwnd);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

fn fill(slot: &mut [u16], text: &str) {
    let limit = slot.len().saturating_sub(1);
    for (target, ch) in slot.iter_mut().zip(text.encode_utf16().take(limit)) {
        *target = ch;
    }
}

pub fn notify(hwnd: HWND, message: &str) {
    let mut nid = data(hwnd);
    nid.uFlags = NIF_INFO;
    nid.dwInfoFlags = NIIF_INFO;
    fill(&mut nid.szInfoTitle, TOOLTIP);
    fill(&mut nid.szInfo, message);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn show_menu(hwnd: HWND, startup_enabled: bool) -> Option<MenuCommand> {
    let text = i18n::text();
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let labels = [
            wide(TOOLTIP),
            wide(text.settings),
            wide(text.start_with_windows),
            wide(text.exit),
        ];
        let _ = AppendMenuW(
            menu,
            MF_STRING | MF_GRAYED,
            HEADER_ID,
            PCWSTR(labels[0].as_ptr()),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, w!(""));
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            MenuCommand::Settings as usize,
            PCWSTR(labels[1].as_ptr()),
        );
        let startup_flags = if startup_enabled {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        let _ = AppendMenuW(
            menu,
            startup_flags,
            MenuCommand::ToggleStartup as usize,
            PCWSTR(labels[2].as_ptr()),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, w!(""));
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            MenuCommand::Exit as usize,
            PCWSTR(labels[3].as_ptr()),
        );
        let _ = SetMenuDefaultItem(menu, MenuCommand::Settings as u32, 0);

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            None,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        MenuCommand::from_id(id.0)
    }
}
