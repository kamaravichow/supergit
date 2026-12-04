//! User preferences persisted between runs through eframe's storage.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const STORAGE_KEY: &str = "supergit.settings";
const MAX_RECENT: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffMode {
    Unified,
    SideBySide,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub recent_repositories: Vec<PathBuf>,
    pub last_repository: Option<PathBuf>,
    pub diff_mode: DiffMode,
    pub dark_mode: bool,
    pub pull_with_rebase: bool,
    pub history_all_branches: bool,
    pub show_output_panel: bool,
    /// Predict merge conflicts with the upstream and default branch.
    pub detect_conflicts: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            recent_repositories: Vec::new(),
            last_repository: None,
            diff_mode: DiffMode::Unified,
            dark_mode: true,
            pull_with_rebase: false,
            history_all_branches: true,
            show_output_panel: false,
            detect_conflicts: true,
        }
    }
}

impl Settings {
    pub fn load(storage: Option<&dyn eframe::Storage>) -> Self {
        storage
            .and_then(|s| eframe::get_value(s, STORAGE_KEY))
            .unwrap_or_default()
    }

    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, STORAGE_KEY, self);
    }

    /// Moves `path` to the front of the recent list.
    pub fn remember_repository(&mut self, path: &Path) {
        self.recent_repositories.retain(|p| p != path);
        self.recent_repositories.insert(0, path.to_path_buf());
        self.recent_repositories.truncate(MAX_RECENT);
        self.last_repository = Some(path.to_path_buf());
    }

    pub fn forget_repository(&mut self, path: &Path) {
        self.recent_repositories.retain(|p| p != path);
        if self.last_repository.as_deref() == Some(path) {
            self.last_repository = None;
        }
    }
}
