//! Starts the app on desktop systems.

// Without this, Windows opens an extra console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    ferrydrop_app_lib::run()
}
