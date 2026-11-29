mod http;
mod release;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use release::Version;

use crate::app;
use crate::settings;

const FIRST_CHECK: Duration = Duration::from_secs(20);
const INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const NOTICE_DELAY: Duration = Duration::from_secs(3);
const UNINSTALLER: &str = "unins000.exe";
const DOWNLOAD_PREFIX: &str = "OhVolumeMixer-Update-";
const INSTALL_ARGS: [&str; 4] = [
    "/VERYSILENT",
    "/SUPPRESSMSGBOXES",
    "/NORESTART",
    "/update=1",
];

fn install_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
}

pub fn is_installed() -> bool {
    install_dir().is_some_and(|dir| dir.join(UNINSTALLER).exists())
}

fn cleanup() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(DOWNLOAD_PREFIX) && name.ends_with(".exe") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn check_and_install() -> bool {
    let Ok(Some(release)) = release::latest() else {
        return false;
    };
    if release.version <= Version::current() {
        return false;
    }
    let Ok(data) = release.download() else {
        return false;
    };
    let path = std::env::temp_dir().join(format!("{DOWNLOAD_PREFIX}{}.exe", release.version));
    if std::fs::write(&path, &data).is_err() {
        return false;
    }
    app::post_boxed(app::WM_APP_UPDATE, Box::new(release.version.to_string()));
    thread::sleep(NOTICE_DELAY);
    Command::new(&path).args(INSTALL_ARGS).spawn().is_ok()
}

pub fn start() {
    cleanup();
    if !is_installed() {
        return;
    }
    thread::spawn(|| {
        thread::sleep(FIRST_CHECK);
        loop {
            if settings::auto_update() && check_and_install() {
                return;
            }
            thread::sleep(INTERVAL);
        }
    });
}
