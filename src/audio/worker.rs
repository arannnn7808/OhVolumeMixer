use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::POINT;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

use super::mixer::Audio;
use crate::system::appinfo::{self, AppVisual};
use crate::system::process;
use crate::system::target::{self, Resolution, Target};
use crate::system::taskbar::Taskbar;
use crate::ui::osd::{self, OsdInfo, Status};

#[derive(Clone, Copy, Debug)]
pub enum Source {
    Foreground,
    Taskbar(POINT),
}

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Adjust(f32),
    ToggleMute,
}

#[derive(Clone, Copy, Debug)]
pub struct Command {
    pub source: Source,
    pub action: Action,
}

static SENDER: OnceLock<Sender<Command>> = OnceLock::new();

const CACHE_TTL: Duration = Duration::from_millis(1500);
const CACHE_RADIUS: i32 = 4;

pub fn start() {
    let (tx, rx) = channel();
    if SENDER.set(tx).is_ok() {
        thread::spawn(move || run(rx));
    }
}

pub fn send(command: Command) {
    if let Some(tx) = SENDER.get() {
        let _ = tx.send(command);
    }
}

fn near(a: POINT, b: POINT) -> bool {
    (a.x - b.x).abs() <= CACHE_RADIUS && (a.y - b.y).abs() <= CACHE_RADIUS
}

fn same_source(a: Source, b: Source) -> bool {
    match (a, b) {
        (Source::Foreground, Source::Foreground) => true,
        (Source::Taskbar(p), Source::Taskbar(q)) => near(p, q),
        _ => false,
    }
}

fn coalesce(commands: Vec<Command>) -> Vec<Command> {
    let mut out: Vec<Command> = Vec::with_capacity(commands.len());
    for command in commands {
        if let (Some(last), Action::Adjust(delta)) = (out.last_mut(), command.action) {
            if let Action::Adjust(previous) = last.action {
                if same_source(last.source, command.source) {
                    last.action = Action::Adjust(previous + delta);
                    continue;
                }
            }
        }
        out.push(command);
    }
    out
}

struct Worker {
    audio: Option<Audio>,
    taskbar: Option<Taskbar>,
    cache: Option<(POINT, Instant, Option<Target>)>,
    visuals: HashMap<String, AppVisual>,
}

impl Worker {
    fn resolve(&mut self, source: Source) -> Resolution {
        match source {
            Source::Foreground => target::foreground(),
            Source::Taskbar(pt) => {
                if let Some((cached_pt, at, cached)) = &self.cache {
                    if near(*cached_pt, pt) && at.elapsed() < CACHE_TTL {
                        let cached = cached.clone();
                        self.cache = Some((pt, Instant::now(), cached.clone()));
                        return cached.into();
                    }
                }
                let found = self.taskbar.as_ref().and_then(|t| t.target_at(pt));
                self.cache = Some((pt, Instant::now(), found.clone()));
                found.into()
            }
        }
    }

    fn visual(&mut self, target: &Target) -> AppVisual {
        self.visuals
            .entry(target.cache_key())
            .or_insert_with(|| appinfo::lookup(target.app_id.as_deref(), target.exe.as_deref()))
            .clone()
    }

    fn prefetch(&mut self) {
        for window in target::app_windows() {
            let pid = process::real_window_pid(window.hwnd);
            if let Some(found) = Target::from_pid(pid) {
                let found = found.with_app_id(target::window_app_id(window.hwnd));
                self.visual(&found);
            }
        }
    }

    fn handle(&mut self, command: Command) {
        let anchor = match command.source {
            Source::Taskbar(pt) => Some(pt),
            Source::Foreground => None,
        };
        let target = match self.resolve(command.source) {
            Resolution::Found(target) => target,
            unresolved => {
                let status = match unresolved {
                    Resolution::Multiple => Status::Multiple,
                    _ => Status::NotFound,
                };
                osd::post(OsdInfo {
                    title: String::new(),
                    status,
                    icon: None,
                    anchor,
                });
                return;
            }
        };
        let level = self.audio.as_ref().and_then(|audio| match command.action {
            Action::Adjust(delta) => audio.adjust(&target, delta),
            Action::ToggleMute => audio.toggle_mute(&target),
        });
        let status = match level {
            Some(level) => Status::Level {
                volume: level.volume,
                previous: level.previous,
                muted: level.muted,
            },
            None => Status::NoAudio,
        };
        let visual = self.visual(&target);
        osd::post(OsdInfo {
            icon: visual.icon,
            title: visual.name.unwrap_or(target.name),
            status,
            anchor,
        });
    }
}

fn run(rx: Receiver<Command>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut worker = Worker {
        audio: Audio::new().ok(),
        taskbar: Taskbar::new(),
        cache: None,
        visuals: HashMap::new(),
    };
    worker.prefetch();
    while let Ok(first) = rx.recv() {
        let mut batch = vec![first];
        batch.extend(rx.try_iter());
        for command in coalesce(batch) {
            worker.handle(command);
        }
    }
}
