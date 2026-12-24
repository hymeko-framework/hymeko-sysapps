#![windows_subsystem = "windows"]
mod monitor;
mod patterns;
mod platform;
mod ui;
fn main() -> eframe::Result {
    ui::run()
}
