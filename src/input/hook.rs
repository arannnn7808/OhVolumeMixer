use std::sync::atomic::{AtomicIsize, Ordering};

use windows::core::Result;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, SetWindowsHookExW, UnhookWindowsHookEx, EVENT_SYSTEM_FOREGROUND, HC_ACTION,
    HHOOK, MSLLHOOKSTRUCT, WH_MOUSE_LL, WINEVENT_OUTOFCONTEXT, WM_MOUSEWHEEL,
};

use super::hotkey::{self, MASK_ALT};
use crate::app;
use crate::audio::worker::{self, Action, Command, Source};
use crate::settings;
use crate::system::target;

const WHEEL_NOTCH: f32 = 120.0;
const MENU_MASK_KEY: u16 = 0xE8;

static HOOK: AtomicIsize = AtomicIsize::new(0);
static FOREGROUND_HOOK: AtomicIsize = AtomicIsize::new(0);

fn set_hook() -> Result<HHOOK> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), Some(HINSTANCE(module.0)), 0)
    }
}

fn release(raw: isize) {
    if raw != 0 {
        unsafe {
            let _ = UnhookWindowsHookEx(HHOOK(raw as *mut _));
        }
    }
}

pub fn install() -> Result<()> {
    let hook = set_hook()?;
    release(HOOK.swap(hook.0 as isize, Ordering::SeqCst));
    unsafe {
        let events = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(foreground_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        FOREGROUND_HOOK.store(events.0 as isize, Ordering::SeqCst);
    }
    Ok(())
}

pub fn reinstall() {
    if HOOK.load(Ordering::SeqCst) == 0 {
        return;
    }
    if let Ok(hook) = set_hook() {
        release(HOOK.swap(hook.0 as isize, Ordering::SeqCst));
    }
}

pub fn uninstall() {
    release(HOOK.swap(0, Ordering::SeqCst));
    let events = FOREGROUND_HOOK.swap(0, Ordering::SeqCst);
    if events != 0 {
        unsafe {
            let _ = UnhookWinEvent(HWINEVENTHOOK(events as *mut _));
        }
    }
}

pub fn send_menu_mask() {
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(MENU_MASK_KEY),
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let inputs = [key(Default::default()), key(KEYEVENTF_KEYUP)];
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

unsafe extern "system" fn foreground_changed(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    reinstall();
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let wheel = code == HC_ACTION as i32 && wparam.0 as u32 == WM_MOUSEWHEEL;
    if wheel && settings::wheel_enabled() && hotkey::modifiers_down(MASK_ALT) {
        let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        let notches = ((info.mouseData >> 16) as u16 as i16) as f32 / WHEEL_NOTCH;
        let source = if target::is_taskbar_point(info.pt) {
            Source::Taskbar(info.pt)
        } else {
            Source::Foreground
        };
        worker::send(Command {
            source,
            action: Action::Adjust(notches * settings::step()),
        });
        app::post(app::WM_APP_MASK, 0);
        return LRESULT(1);
    }
    CallNextHookEx(None, code, wparam, lparam)
}
