#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(error) = vov_lib::run() {
        eprintln!("Void Of Voltage failed to start: {error}");
        std::process::exit(1);
    }
}
