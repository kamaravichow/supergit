//! The Code Map view: the scanned map plus how the user is looking at it.

use std::collections::HashSet;
use std::path::Path;

use egui::Vec2;

use crate::background::Task;
use crate::codemap::{CodeMap, FileCategory};
use crate::git::cli;

/// Git facts about the selected file, loaded in the background.
#[derive(Debug, Clone, Default)]
pub struct FileHistory {
    pub path: String,
    /// `(time, author, summary)` of the last commit touching the file.
    pub last_commit: Option<(i64, String, String)>,
    pub created: Option<i64>,
}

/// Pan, zoom and filters of the map canvas.
pub struct MapView {
    pub offset: Vec2,
    pub zoom: f32,
    pub selected: Option<usize>,
    pub search: String,
    pub hidden: HashSet<FileCategory>,
    pub collapsed: HashSet<String>,
    /// Fit the whole map into the canvas on the next frame.
    pub fit_requested: bool,
    /// Center this world position on the next frame.
    pub center_on: Option<egui::Pos2>,
    /// Select this file, unfold its folder and centre on it once laid out.
    pub search_focus: Option<usize>,
}

impl Default for MapView {
    fn default() -> Self {
        Self {
            offset: Vec2::ZERO,
            zoom: 1.0,
            selected: None,
            search: String::new(),
            hidden: HashSet::new(),
            collapsed: HashSet::new(),
            fit_requested: true,
            center_on: None,
            search_focus: None,
        }
    }
}

/// Folders start collapsed in repositories with more files than this.
const COLLAPSE_ABOVE_FILES: usize = 150;

#[derive(Default)]
pub struct CodeMapState {
    pub map: Option<CodeMap>,
    pub error: Option<String>,
    pub view: MapView,
    scan: Task<Result<CodeMap, String>>,
    pub history: Option<FileHistory>,
    history_task: Task<FileHistory>,
}

impl CodeMapState {
    pub fn is_scanning(&self) -> bool {
        self.scan.is_running()
    }

    /// Starts a scan the first time the map is shown.
    pub fn ensure_scanned(&mut self, git_dir: &Path) {
        if self.map.is_none() && self.error.is_none() && !self.scan.is_running() {
            self.rescan(git_dir);
        }
    }

    pub fn rescan(&mut self, git_dir: &Path) {
        let git_dir = git_dir.to_path_buf();
        self.scan.spawn(move || CodeMap::scan(&git_dir).map_err(|e| e.to_string()));
    }

    pub fn poll(&mut self) {
        if let Some(result) = self.scan.poll() {
            match result {
                Ok(map) => {
                    if map.files.len() > COLLAPSE_ABOVE_FILES && self.map.is_none() {
                        self.view.collapsed = map.files.iter().map(|f| f.dir.clone()).collect();
                    }
                    if self.view.selected.is_some_and(|i| i >= map.files.len()) {
                        self.view.selected = None;
                    }
                    self.map = Some(map);
                    self.error = None;
                    self.view.fit_requested = true;
                }
                Err(error) => self.error = Some(error),
            }
        }
        if let Some(history) = self.history_task.poll() {
            self.history = Some(history);
        }
    }

    /// Selects a file (its index and path) and loads its history.
    pub fn select(&mut self, file: Option<(usize, &str)>, workdir: &Path) {
        self.view.selected = file.map(|(index, _)| index);
        self.history = None;
        let Some((_, path)) = file else { return };
        let (workdir, path) = (workdir.to_path_buf(), path.to_owned());
        self.history_task.spawn(move || load_history(&workdir, &path));
    }
}

fn load_history(workdir: &Path, path: &str) -> FileHistory {
    let last_commit = cli::last_commit_for(workdir, path).run().ok().and_then(|out| {
        let mut parts = out.trim().splitn(3, '\t');
        let time = parts.next()?.parse().ok()?;
        Some((time, parts.next()?.to_owned(), parts.next().unwrap_or_default().to_owned()))
    });
    let created = cli::creation_times_for(workdir, path)
        .run()
        .ok()
        .and_then(|out| out.lines().last().and_then(|l| l.trim().parse().ok()));
    FileHistory { path: path.to_owned(), last_commit, created }
}
