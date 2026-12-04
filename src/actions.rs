//! Everything the user can ask the app to do. UI code only emits actions;
//! [`crate::app::SuperGitApp`] applies them after the frame is drawn.

use std::path::PathBuf;

use git2::Oid;

use crate::git::{ChangeArea, FileChange, HunkId, ResetMode};
use crate::ui::dialogs::Dialog;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Changes,
    History,
    Review,
    Map,
}

impl View {
    pub const ALL: [View; 4] = [View::Changes, View::History, View::Review, View::Map];

    pub fn title(self) -> &'static str {
        match self {
            View::Changes => "Changes",
            View::History => "Commit Graph",
            View::Review => "Review",
            View::Map => "Code Map",
        }
    }

    /// The digit used with the command key to switch to this view.
    pub fn shortcut_digit(self) -> &'static str {
        match self {
            View::Changes => "1",
            View::History => "2",
            View::Review => "3",
            View::Map => "4",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Action {
    // Repository
    PickRepositoryFolder,
    PickFolderToInit,
    InitRepository(PathBuf),
    OpenRepository(PathBuf),
    CloseRepository,
    ForgetRecent(PathBuf),
    Refresh,
    SetView(View),
    ShowDialog(Dialog),
    OpenCommandPalette,
    ToggleDarkMode,
    SetConflictDetection(bool),

    // Working tree
    SelectChange(ChangeArea, String),
    SelectConflict(String),
    StageFile(String),
    UnstageFile(String),
    StageAll,
    UnstageAll,
    DiscardFile(FileChange),
    DiscardAll,
    StageHunk(String, HunkId),
    UnstageHunk(String, HunkId),
    DiscardHunk(String, HunkId),
    IgnorePattern(String),
    ResolveConflict { path: String, ours: bool },
    MarkResolved(String),
    /// Write the merge tool's output and stage the file.
    SaveMergeResolution,
    Commit { amend: bool },

    // Branches
    CheckoutBranch(String),
    CheckoutRemoteBranch(String),
    CheckoutCommit(Oid),
    CreateBranch { name: String, start: Option<Oid>, checkout: bool },
    RenameBranch { old: String, new: String },
    DeleteBranch(String),
    DeleteRemoteBranch(String),
    MergeBranch(String),
    RebaseOnto(String),
    SetUpstream { branch: String, upstream: Option<String> },

    // Remotes
    Fetch,
    Pull,
    Push { force: bool },
    AddRemote { name: String, url: String },
    RemoveRemote(String),
    Clone { url: String, destination: PathBuf },

    // History
    SelectCommit(Oid),
    SelectCommitFile(usize),
    LoadMoreHistory,
    /// Open the Review view comparing `head` against `base`.
    Compare { base: String, head: String },
    CherryPick(Oid),
    Revert(Oid),
    Reset(Oid, ResetMode),
    AbortOperation,
    ContinueOperation,

    // Tags
    CreateTag { name: String, target: Oid, message: String },
    DeleteTag(String),
    PushTag(String),

    // Stashes
    StashSave { message: String, include_untracked: bool },
    StashApply(usize),
    StashPop(usize),
    StashDrop(usize),
    ShowStash(Oid),

    // Files and the OS
    Blame(String),
    OpenFile(String),
    RevealInFileManager(Option<String>),
    OpenTerminal,
    CopyText(String),
}
