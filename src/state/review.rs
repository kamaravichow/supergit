//! The Review view: a pull-request style comparison of two branches.

use std::collections::HashSet;

use crate::git::{Comparison, GitRepo};

#[derive(Default)]
pub struct ReviewState {
    /// Branch the changes would be merged into.
    pub base: String,
    /// Branch with the changes.
    pub head: String,
    pub comparison: Option<Comparison>,
    pub error: Option<String>,
    pub selected_file: usize,
    /// Paths the reviewer has marked as viewed.
    pub viewed: HashSet<String>,
}

impl ReviewState {
    /// Fills in sensible branches the first time the view is opened.
    pub fn ensure_defaults(&mut self, repo: &GitRepo, current_branch: Option<&str>) {
        if self.base.is_empty() {
            self.base = repo.default_branch().unwrap_or_else(|| "main".to_owned());
        }
        if self.head.is_empty() {
            self.head = current_branch.unwrap_or("HEAD").to_owned();
        }
        if self.comparison.is_none() && self.error.is_none() {
            self.reload(repo);
        }
    }

    /// Compares `base` with `head`. Viewed marks are kept only for a reload
    /// of the same pair of branches.
    pub fn set_branches(&mut self, repo: &GitRepo, base: String, head: String) {
        if base != self.base || head != self.head {
            self.viewed.clear();
            self.selected_file = 0;
        }
        self.base = base;
        self.head = head;
        self.reload(repo);
    }

    pub fn reload(&mut self, repo: &GitRepo) {
        match repo.compare(&self.base, &self.head) {
            Ok(comparison) => {
                self.selected_file = self.selected_file.min(comparison.files.len().saturating_sub(1));
                self.comparison = Some(comparison);
                self.error = None;
            }
            Err(error) => {
                self.comparison = None;
                self.error = Some(error.to_string());
            }
        }
    }

    pub fn file_count(&self) -> usize {
        self.comparison.as_ref().map_or(0, |c| c.files.len())
    }

    pub fn toggle_viewed(&mut self, path: &str) {
        if !self.viewed.remove(path) {
            self.viewed.insert(path.to_owned());
        }
    }

    /// Index of the next file not yet viewed after the selected one.
    pub fn next_unviewed(&self) -> Option<usize> {
        let files = &self.comparison.as_ref()?.files;
        let count = files.len();
        (1..=count)
            .map(|offset| (self.selected_file + offset) % count)
            .find(|&i| !self.viewed.contains(&files[i].path))
    }
}
