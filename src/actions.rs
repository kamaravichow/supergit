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
