//! Plain data types describing repository state. They hold no git2 handles,
//! so the UI can keep them around freely between frames.

use git2::Oid;

/// How a file differs from its base, in one of the two change areas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    TypeChanged,
    Untracked,
    Conflicted,
}

impl ChangeKind {
    pub fn letter(self) -> &'static str {
        match self {
            ChangeKind::Added => "A",
            ChangeKind::Modified => "M",
            ChangeKind::Deleted => "D",
            ChangeKind::Renamed => "R",
            ChangeKind::TypeChanged => "T",
            ChangeKind::Untracked => "U",
            ChangeKind::Conflicted => "!",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ChangeKind::Added => "Added",
            ChangeKind::Modified => "Modified",
            ChangeKind::Deleted => "Deleted",
            ChangeKind::Renamed => "Renamed",
            ChangeKind::TypeChanged => "Type changed",
            ChangeKind::Untracked => "Untracked",
            ChangeKind::Conflicted => "Conflicted",
        }
    }
}

/// Which side of the index a working-tree change lives on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChangeArea {
    /// Index vs working tree (not yet staged).
    Unstaged,
    /// HEAD vs index (staged for the next commit).
    Staged,
}

#[derive(Debug, Clone)]
pub struct FileChange {
    pub path: String,
    /// Previous path for renames.
    pub old_path: Option<String>,
    pub kind: ChangeKind,
}

/// Snapshot of the working tree and index.
#[derive(Debug, Clone, Default)]
pub struct WorkingTreeStatus {
    pub unstaged: Vec<FileChange>,
    pub staged: Vec<FileChange>,
    pub conflicted: Vec<FileChange>,
}

impl WorkingTreeStatus {
    pub fn is_clean(&self) -> bool {
        self.unstaged.is_empty() && self.staged.is_empty() && self.conflicted.is_empty()
    }

    pub fn files(&self, area: ChangeArea) -> &[FileChange] {
        match area {
            ChangeArea::Unstaged => &self.unstaged,
            ChangeArea::Staged => &self.staged,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CommitInfo {
    pub id: Oid,
    pub short_id: String,
    pub summary: String,
    pub message: String,
    pub author_name: String,
    pub author_email: String,
    pub committer_name: String,
    /// Seconds since the Unix epoch.
    pub time: i64,
    pub parents: Vec<Oid>,
}

/// Size of a commit's change against its first parent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CommitStats {
    pub files: usize,
    pub insertions: usize,
    pub deletions: usize,
}

#[derive(Debug, Clone)]
pub struct BranchInfo {
    /// Short name, e.g. `main` or `origin/main`.
    pub name: String,
    pub is_remote: bool,
    pub is_head: bool,
    pub target: Option<Oid>,
    /// Short name of the upstream branch, for local branches.
    pub upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
}

#[derive(Debug, Clone)]
pub struct TagInfo {
    pub name: String,
    pub target: Oid,
    pub message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct StashInfo {
    pub index: usize,
    pub message: String,
    pub id: Oid,
}

#[derive(Debug, Clone)]
pub struct RemoteInfo {
    pub name: String,
    pub url: String,
}

/// What HEAD currently points at.
#[derive(Debug, Clone, Default)]
pub struct HeadInfo {
    /// Branch name, or `None` when detached or unborn.
    pub branch: Option<String>,
    pub commit: Option<Oid>,
    pub is_detached: bool,
}

impl HeadInfo {
    pub fn label(&self) -> String {
        match (&self.branch, self.commit) {
            (Some(name), _) => name.clone(),
            (None, Some(id)) => format!("detached at {}", short_oid(id)),
            (None, None) => "no commits yet".to_owned(),
        }
    }
}

/// An in-progress operation that needs the user's attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoOperation {
    None,
    Merge,
    Rebase,
    CherryPick,
    Revert,
    Bisect,
    Other,
}

impl RepoOperation {
    pub fn label(self) -> Option<&'static str> {
        match self {
            RepoOperation::None => None,
            RepoOperation::Merge => Some("Merge in progress"),
            RepoOperation::Rebase => Some("Rebase in progress"),
            RepoOperation::CherryPick => Some("Cherry-pick in progress"),
            RepoOperation::Revert => Some("Revert in progress"),
            RepoOperation::Bisect => Some("Bisect in progress"),
            RepoOperation::Other => Some("Operation in progress"),
        }
    }

    /// The `git` sub-command that can abort this operation, if any.
    pub fn abort_command(self) -> Option<&'static str> {
        match self {
            RepoOperation::Merge => Some("merge"),
            RepoOperation::Rebase => Some("rebase"),
            RepoOperation::CherryPick => Some("cherry-pick"),
            RepoOperation::Revert => Some("revert"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
}

impl ResetMode {
    pub fn label(self) -> &'static str {
        match self {
            ResetMode::Soft => "Soft (keep changes staged)",
            ResetMode::Mixed => "Mixed (keep changes unstaged)",
            ResetMode::Hard => "Hard (discard all changes)",
        }
    }
}

/// One line of `git blame` output.
#[derive(Debug, Clone)]
pub struct BlameLine {
    pub line_no: usize,
    pub content: String,
    pub commit: Oid,
    pub author: String,
    pub time: i64,
}

pub fn short_oid(id: Oid) -> String {
    let mut s = id.to_string();
    s.truncate(7);
    s
}
