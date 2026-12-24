#![windows_subsystem = "windows"]
mod apps;
mod gpu;
mod monitor;
mod patterns;
mod platform;
mod ui;
fn main() -> eframe::Result {
    ui::run()
}
