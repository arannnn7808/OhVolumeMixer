use std::collections::HashMap;

use windows::core::{Interface, Result};
use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::{
    eRender, AudioSessionStateExpired, IAudioSessionControl, IAudioSessionControl2,
    IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

use crate::system::process;
use crate::system::target::Target;

pub struct Level {
    pub volume: f32,
    pub previous: f32,
    pub muted: bool,
}

pub struct Audio {
    devices: IMMDeviceEnumerator,
}

struct Session {
    pid: u32,
    volume: ISimpleAudioVolume,
}

impl Audio {
    pub fn new() -> Result<Self> {
        let devices = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        Ok(Self { devices })
    }

    fn sessions(&self) -> Vec<Session> {
        let mut out = Vec::new();
        unsafe {
            let Ok(collection) = self
                .devices
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            else {
                return out;
            };
            let count = collection.GetCount().unwrap_or(0);
            for i in 0..count {
                let Ok(device) = collection.Item(i) else {
                    continue;
                };
                let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                    continue;
                };
                let Ok(list) = manager.GetSessionEnumerator() else {
                    continue;
                };
                for j in 0..list.GetCount().unwrap_or(0) {
                    if let Some(session) = list.GetSession(j).ok().and_then(|c| to_session(&c)) {
                        out.push(session);
                    }
                }
            }
        }
        out
    }

    fn matching(&self, target: &Target) -> Vec<ISimpleAudioVolume> {
        let sessions = self.sessions();
        let exe_name = target.exe_name();
        let mut names: HashMap<u32, Option<String>> = HashMap::new();
        let mut name_of = |pid: u32| {
            names
                .entry(pid)
                .or_insert_with(|| process::exe_path(pid).map(|p| process::file_name(&p)))
                .clone()
        };

        let direct: Vec<ISimpleAudioVolume> = sessions
            .iter()
            .filter(|s| {
                (target.pid != 0 && s.pid == target.pid)
                    || (exe_name.is_some() && name_of(s.pid) == exe_name)
            })
            .map(|s| s.volume.clone())
            .collect();
        if !direct.is_empty() || target.pid == 0 || exe_name.as_deref() == Some("explorer.exe") {
            return direct;
        }

        let parents = process::parent_map();
        sessions
            .iter()
            .filter(|s| process::is_descendant(s.pid, target.pid, &parents))
            .map(|s| s.volume.clone())
            .collect()
    }

    pub fn adjust(&self, target: &Target, delta: f32) -> Option<Level> {
        let volumes = self.matching(target);
        let first = volumes.first()?;
        unsafe {
            let current = volumes
                .iter()
                .filter_map(|v| v.GetMasterVolume().ok())
                .fold(0.0f32, f32::max);
            let muted = first.GetMute().map(|m| m.as_bool()).unwrap_or(false);
            let level = ((current + delta) * 100.0).round().clamp(0.0, 100.0) / 100.0;
            let unmute = muted && delta != 0.0;
            for v in &volumes {
                let _ = v.SetMasterVolume(level, std::ptr::null());
                if unmute {
                    let _ = v.SetMute(false, std::ptr::null());
                }
            }
            Some(Level {
                volume: level,
                previous: current,
                muted: muted && !unmute,
            })
        }
    }

    pub fn toggle_mute(&self, target: &Target) -> Option<Level> {
        let volumes = self.matching(target);
        let first = volumes.first()?;
        unsafe {
            let muted = !first.GetMute().map(|m| m.as_bool()).unwrap_or(false);
            for v in &volumes {
                let _ = v.SetMute(muted, std::ptr::null());
            }
            let volume = first.GetMasterVolume().unwrap_or(0.0);
            Some(Level {
                volume,
                previous: volume,
                muted,
            })
        }
    }
}

fn to_session(control: &IAudioSessionControl) -> Option<Session> {
    unsafe {
        if control.GetState().ok()? == AudioSessionStateExpired {
            return None;
        }
        let control2: IAudioSessionControl2 = control.cast().ok()?;
        if control2.IsSystemSoundsSession() == S_OK {
            return None;
        }
        Some(Session {
            pid: control2.GetProcessId().ok()?,
            volume: control.cast().ok()?,
        })
    }
}
