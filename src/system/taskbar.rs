use std::path::Path;

use windows::core::GUID;
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTreeWalker,
};
use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KNOWN_FOLDER_FLAG};

use super::process;
use super::target::{self, Target};

const WIN11_BUTTON: &str = "Taskbar.TaskListButtonAutomationPeer";
const WIN10_TASKLIST: &str = "MSTaskListWClass";
const MAX_DEPTH: usize = 8;

pub struct Taskbar {
    uia: IUIAutomation,
    walker: IUIAutomationTreeWalker,
}

struct Button {
    name: String,
    app_id: String,
}

fn class_of(element: &IUIAutomationElement) -> String {
    unsafe { element.CurrentClassName() }
        .map(|b| b.to_string())
        .unwrap_or_default()
}

impl Taskbar {
    pub fn new() -> Option<Self> {
        unsafe {
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            let walker = uia.RawViewWalker().ok()?;
            Some(Self { uia, walker })
        }
    }

    pub fn target_at(&self, pt: POINT) -> Option<Target> {
        let button = self.button_at(pt)?;
        let app_id = button
            .app_id
            .strip_prefix("Appid:")
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty());
        let mut target = resolve(&button)?.with_app_id(app_id);
        if let Some(label) = button_label(&button.name) {
            target.name = label;
        }
        Some(target)
    }

    fn button_at(&self, pt: POINT) -> Option<Button> {
        unsafe {
            let mut element = self.uia.ElementFromPoint(pt).ok()?;
            for _ in 0..MAX_DEPTH {
                let parent = self.walker.GetParentElement(&element).ok();
                let is_button = class_of(&element) == WIN11_BUTTON
                    || parent.as_ref().map(class_of).as_deref() == Some(WIN10_TASKLIST);
                if is_button {
                    return Some(Button {
                        name: element
                            .CurrentName()
                            .map(|b| b.to_string())
                            .unwrap_or_default(),
                        app_id: element
                            .CurrentAutomationId()
                            .map(|b| b.to_string())
                            .unwrap_or_default(),
                    });
                }
                element = parent?;
            }
            None
        }
    }
}

fn expand_known_folder(app_id: &str) -> Option<String> {
    let rest = app_id.strip_prefix('{')?;
    let end = rest.find('}')?;
    let guid = GUID::try_from(&rest[..end]).ok()?;
    let tail = rest[end + 1..].trim_start_matches('\\');
    unsafe {
        let base = SHGetKnownFolderPath(&guid, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let text = base.to_string().ok();
        CoTaskMemFree(Some(base.0 as *const _));
        text.map(|b| format!("{b}\\{tail}"))
    }
}

fn resolve(button: &Button) -> Option<Target> {
    let app_id = button
        .app_id
        .strip_prefix("Appid:")
        .unwrap_or(&button.app_id)
        .trim()
        .to_string();
    let windows = target::app_windows();
    let entries: Vec<(u32, String)> = windows
        .iter()
        .map(|w| (process::real_window_pid(w.hwnd), w.title.to_lowercase()))
        .collect();

    if !app_id.is_empty() {
        for (window, (pid, _)) in windows.iter().zip(&entries) {
            let id = target::window_app_id(window.hwnd).or_else(|| target::process_app_id(*pid));
            if id.is_some_and(|id| id.eq_ignore_ascii_case(&app_id)) {
                return Target::from_pid(*pid);
            }
        }

        if app_id.to_lowercase().ends_with(".exe") {
            let exe = process::file_name(&app_id.replace('\\', "/"));
            for (pid, _) in &entries {
                let same = process::exe_path(*pid).is_some_and(|p| process::file_name(&p) == exe);
                if same {
                    return Target::from_pid(*pid);
                }
            }
            let full = expand_known_folder(&app_id).unwrap_or_else(|| app_id.clone());
            if Path::new(&full).exists() {
                return Some(Target::from_exe(full));
            }
        }
    }

    let name = button.name.to_lowercase();
    if name.is_empty() {
        return None;
    }

    let by_title = entries
        .iter()
        .filter(|(_, title)| title.chars().count() >= 2 && name.starts_with(title.as_str()))
        .max_by_key(|(_, title)| title.len());
    if let Some((pid, _)) = by_title {
        return Target::from_pid(*pid);
    }

    for (pid, title) in &entries {
        let Some(path) = process::exe_path(*pid) else {
            continue;
        };
        let display = process::display_name(&path).to_lowercase();
        let stem = Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let head = name.split(" - ").next().unwrap_or(&name);
        let matches = (!display.is_empty() && name.starts_with(&display))
            || (stem.len() >= 3 && name.starts_with(&stem))
            || (head.chars().count() >= 3 && title.contains(head));
        if matches {
            return Target::from_pid(*pid);
        }
    }
    None
}

fn button_label(name: &str) -> Option<String> {
    let (head, _) = name.split_once(':')?;
    let head = head.trim();
    (!head.is_empty()).then(|| head.to_string())
}
