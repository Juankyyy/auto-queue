#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod ui;

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    ui::run()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("{} requires Windows.", lol_auto_queue::APP_NAME);
}
