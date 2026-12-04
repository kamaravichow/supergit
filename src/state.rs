//! The open repository plus everything read from it, cached for drawing.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use git2::Oid;

use crate::git::graph::{self, GraphRow};
use crate::git::stats::StatsCache;
use crate::git::*;

pub const HISTORY_PAGE: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeSelection {
    Working(ChangeArea, String),
    Conflict(String),
}

#[derive(Debug, Default)]
pub struct CommitMessage {
    pub summary: String,
    pub body: String,
    pub amend: bool,
}

impl CommitMessage {
    pub fn full_text(&self) -> String {
        let summary = self.summary.trim();
        let body = self.body.trim();
        if body.is_empty() { summary.to_owned() } else { format!("{summary}\n\n{body}") }
    }

    pub fn set_from(&mut self, message: &str) {
        let (summary, body) = message.split_once('\n').unwrap_or((message, ""));
        self.summary = summary.trim().to_owned();
        self.body = body.trim().to_owned();
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Default)]
pub struct HistoryState {
    pub commits: Vec<CommitInfo>,
    pub graph: Vec<GraphRow>,
    pub labels: HashMap<Oid, Vec<RefLabel>>,
    /// Lines and files changed per commit, filled in the background.
    pub stats: StatsCache,
    /// Rows (positions in `visible_indices`) shown in the list last frame.
    pub viewport: std::ops::Range<usize>,
    pub limit: usize,
    pub search: String,
    pub selected: Option<CommitInfo>,
    pub files: Vec<FileDiff>,
    pub selected_file: usize,
    pub scroll_to_selected: bool,
}

impl HistoryState {
    pub fn has_more(&self) -> bool {
        self.commits.len() >= self.limit
    }

    /// Indices of commits matching the search text (all when it is empty).
    pub fn visible_indices(&self) -> Vec<usize> {
        let needle = self.search.trim().to_lowercase();
        if needle.is_empty() {
            return (0..self.commits.len()).collect();
        }
        self.commits
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                c.message.to_lowercase().contains(&needle)
                    || c.author_name.to_lowercase().contains(&needle)
                    || c.author_email.to_lowercase().contains(&needle)
                    || c.id.to_string().starts_with(&needle)
            })
            .map(|(i, _)| i)
            .collect()
    }
}

pub struct BlameView {
    pub path: String,
    pub lines: Vec<BlameLine>,
}

pub struct RepoState {
    pub repo: GitRepo,
    pub head: HeadInfo,
    pub operation: RepoOperation,
    pub status: WorkingTreeStatus,
    pub branches: Vec<BranchInfo>,
    pub tags: Vec<TagInfo>,
    pub stashes: Vec<StashInfo>,
    pub remotes: Vec<RemoteInfo>,
    pub selection: Option<ChangeSelection>,
    pub scroll_to_selection: bool,
    pub working_diff: Option<FileDiff>,
    pub message: CommitMessage,
    pub history: HistoryState,
    pub blame: Option<BlameView>,
}

impl RepoState {
    pub fn open(path: &Path, all_refs: bool) -> Result<Self> {
        Self::from_repo(GitRepo::open(path)?, all_refs)
    }

    pub fn init(path: &Path, all_refs: bool) -> Result<Self> {
        Self::from_repo(GitRepo::init(path)?, all_refs)
    }

    fn from_repo(repo: GitRepo, all_refs: bool) -> Result<Self> {
        let mut state = Self {
            repo,
            head: HeadInfo::default(),
            operation: RepoOperation::None,
            status: WorkingTreeStatus::default(),
            branches: Vec::new(),
            tags: Vec::new(),
            stashes: Vec::new(),
            remotes: Vec::new(),
            selection: None,
            scroll_to_selection: false,
            working_diff: None,
            message: CommitMessage::default(),
            history: HistoryState { limit: HISTORY_PAGE, ..Default::default() },
            blame: None,
        };
        state.refresh(all_refs)?;
        if let Some(prepared) = state.repo.prepared_message() {
            state.message.set_from(&prepared);
        }
        Ok(state)
    }

    /// Re-reads everything from disk, keeping selections that are still valid.
    pub fn refresh(&mut self, all_refs: bool) -> Result<()> {
        self.head = self.repo.head_info();
        self.operation = self.repo.operation();
        self.status = self.repo.status()?;
        self.branches = self.repo.branches()?;
        self.tags = self.repo.tags()?;
        self.stashes = self.repo.stashes()?;
        self.remotes = self.repo.remotes()?;
        self.keep_selection_valid();
        self.reload_working_diff();
        self.reload_history(all_refs)?;
        Ok(())
    }

    pub fn current_branch(&self) -> Option<&BranchInfo> {
        self.branches.iter().find(|b| b.is_head && !b.is_remote)
    }

    pub fn local_branches(&self) -> impl Iterator<Item = &BranchInfo> {
        self.branches.iter().filter(|b| !b.is_remote)
    }

    pub fn remote_branches(&self) -> impl Iterator<Item = &BranchInfo> {
        self.branches.iter().filter(|b| b.is_remote)
    }

    // ------------------------------------------------------------------------
    // Working tree selection

    pub fn select_change(&mut self, selection: ChangeSelection) {
        self.selection = Some(selection);
        self.reload_working_diff();
    }

    /// Moves selection to the neighbor in `area` before `path` is staged/unstaged,
    /// so repeated Space presses walk down the list instead of bouncing between lists.
    pub fn advance_selection_past(&mut self, area: ChangeArea, path: &str) {
        if self.selection != Some(ChangeSelection::Working(area, path.to_owned())) {
            return;
        }
        let files = self.status.files(area);
        let Some(idx) = files.iter().position(|c| c.path == path) else { return };
        let neighbor = files.get(idx + 1).or_else(|| idx.checked_sub(1).and_then(|i| files.get(i)));
        if let Some(next) = neighbor {
            self.selection = Some(ChangeSelection::Working(area, next.path.clone()));
            self.scroll_to_selection = true;
        }
    }

    pub fn reload_working_diff(&mut self) {
        self.working_diff = match &self.selection {
            Some(ChangeSelection::Working(area, path)) => {
                self.repo.working_file_diff(path, *area).ok()
            }
            Some(ChangeSelection::Conflict(path)) => self.repo.conflict_view(path).ok(),
            None => None,
        };
    }

    /// Drops the selection when the file left its list; if it moved between
    /// staged and unstaged, follows it.
    fn keep_selection_valid(&mut self) {
        let Some(selection) = self.selection.clone() else { return };
        let in_area = |area: ChangeArea, path: &str| {
            self.status.files(area).iter().any(|c| c.path == path)
        };
        self.selection = match selection {
            ChangeSelection::Working(area, path) => {
                let other = match area {
                    ChangeArea::Staged => ChangeArea::Unstaged,
                    ChangeArea::Unstaged => ChangeArea::Staged,
                };
                if in_area(area, &path) {
                    Some(ChangeSelection::Working(area, path))
                } else if in_area(other, &path) {
                    Some(ChangeSelection::Working(other, path))
                } else {
                    None
                }
            }
            ChangeSelection::Conflict(path) => self
                .status
                .conflicted
                .iter()
                .any(|c| c.path == path)
                .then_some(ChangeSelection::Conflict(path)),
        };
    }

    // ------------------------------------------------------------------------
    // History

    pub fn reload_history(&mut self, all_refs: bool) -> Result<()> {
        self.history.commits = self.repo.commits(self.history.limit, all_refs)?;
        self.history.graph = graph::layout(&self.history.commits);
        self.history.labels = self.repo.ref_labels()?;
        let ids = self.history.commits.iter().map(|c| c.id);
        self.history.stats.request(self.repo.git_dir().to_path_buf(), ids);
        if let Some(selected) = self.history.selected.as_ref().map(|c| c.id) {
            // Keep showing the commit if it still exists (it may be a stash).
            if self.repo.commit_info(selected).is_err() {
                self.clear_commit_selection();
            }
        }
        Ok(())
    }

    pub fn load_more_history(&mut self, all_refs: bool) -> Result<()> {
        self.history.limit += HISTORY_PAGE;
        self.reload_history(all_refs)
    }

    pub fn select_commit(&mut self, id: Oid) -> Result<()> {
        if self.history.selected.as_ref().is_some_and(|c| c.id == id) {
            return Ok(());
        }
        self.history.selected = Some(self.repo.commit_info(id)?);
        self.history.files = self.repo.commit_diff(id)?;
        self.history.selected_file = 0;
        Ok(())
    }

    fn clear_commit_selection(&mut self) {
        self.history.selected = None;
        self.history.files.clear();
        self.history.selected_file = 0;
    }
}
