//! SuperGit — a desktop Git client written in Rust.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod app;
mod background;
mod codemap;
mod git;
mod jobs;
mod platform;
mod settings;
mod state;
mod ui;

fn main() -> eframe::Result {
    // `supergit [path]` opens that folder; relative paths resolve against the shell's cwd.
    let initial_path = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .map(|p| std::fs::canonicalize(&p).unwrap_or(p));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SuperGit")
            .with_app_id("supergit")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([960.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "SuperGit",
        options,
        Box::new(|cc| Ok(Box::new(app::SuperGitApp::new(cc, initial_path)))),
    )
}
