//! Hand-offs to the operating system: file manager, terminal, default apps.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result};

/// Shows a file or folder in Finder / Explorer / the desktop file manager.
pub fn reveal_in_file_manager(path: &Path) -> Result<()> {
    let mut command = if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        if path.is_file() {
            c.arg("-R");
        }
        c.arg(path);
        c
    } else if cfg!(target_os = "windows") {
        let mut c = Command::new("explorer");
        if path.is_file() {
            c.arg(format!("/select,{}", path.display()));
        } else {
            c.arg(path);
        }
        c
    } else {
        let folder = if path.is_file() { path.parent().unwrap_or(path) } else { path };
        let mut c = Command::new("xdg-open");
        c.arg(folder);
        c
    };
    command.spawn().context("Could not open the file manager")?;
    Ok(())
}

/// Opens a file with the application the OS associates with it.
pub fn open_with_default_app(path: &Path) -> Result<()> {
    let mut command = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(target_os = "windows") {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    } else {
        Command::new("xdg-open")
    };
    command.arg(path).spawn().context("Could not open the file")?;
    Ok(())
}

/// Opens a terminal window in `folder`.
pub fn open_terminal(folder: &Path) -> Result<()> {
    let result = if cfg!(target_os = "macos") {
        Command::new("open").args(["-a", "Terminal"]).arg(folder).spawn()
    } else if cfg!(target_os = "windows") {
        Command::new("cmd").args(["/C", "start", "cmd"]).current_dir(folder).spawn()
    } else {
        Command::new("x-terminal-emulator").current_dir(folder).spawn()
    };
    result.context("Could not open a terminal")?;
    Ok(())
}
