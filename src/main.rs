#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod config;
mod i18n;
mod input;
mod settings;
mod system;
mod ui;

fn main() {
    if let Err(e) = app::run() {
        app::fatal(&format!("OhVolumeMixer\n\n{e}"));
    }
}
