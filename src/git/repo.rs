//! `GitRepo`: every local repository operation the client performs, built on git2.
//! Network operations live in [`super::cli`].

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use git2::build::CheckoutBuilder;
use git2::{
    ApplyLocation, ApplyOptions, BranchType, Commit, Diff, DiffFindOptions, DiffOptions,
    IndexAddOption, ObjectType, Oid, Repository, RepositoryState, ResetType, Sort, Status,
    StatusOptions, Tree,
};

use super::diff::{FileDiff, Hunk, HunkId, LineKind, DiffLine, collect_file_diffs};
use super::models::*;

/// Most commits listed when comparing two branches.
const COMPARE_COMMIT_LIMIT: usize = 500;

/// The difference between two branches, as a pull request would show it.
#[derive(Debug, Clone, Default)]
pub struct Comparison {
    pub files: Vec<FileDiff>,
    pub commits: Vec<CommitInfo>,
}

pub struct GitRepo {
    repo: Repository,
    workdir: PathBuf,
}

/// A branch or tag pointing at a commit, used to decorate the history.
#[derive(Debug, Clone)]
pub struct RefLabel {
    pub name: String,
    pub kind: RefLabelKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefLabelKind {
    Head,
    LocalBranch,
    RemoteBranch,
    Tag,
}

impl GitRepo {
    // ----------------------------------------------------------------------------
    // Opening

    /// Opens the repository containing `path` (the folder itself or any parent).
    pub fn open(path: &Path) -> Result<Self> {
        let repo = Repository::discover(path)
            .with_context(|| format!("{} is not inside a Git repository", path.display()))?;
        Self::from_repository(repo)
    }

    /// Creates a new repository in `path`.
    pub fn init(path: &Path) -> Result<Self> {
        let repo = Repository::init(path)
            .with_context(|| format!("Could not initialise a repository in {}", path.display()))?;
        Self::from_repository(repo)
    }

    fn from_repository(repo: Repository) -> Result<Self> {
        let workdir = repo
            .workdir()
            .ok_or_else(|| anyhow!("Bare repositories are not supported"))?
            .to_path_buf();
        Ok(Self { repo, workdir })
    }

    /// The `.git` directory, for opening a second handle on another thread.
    pub fn git_dir(&self) -> &Path {
        self.repo.path()
    }

    pub fn workdir(&self) -> &Path {
        &self.workdir
    }

    pub fn name(&self) -> String {
        self.workdir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.workdir.display().to_string())
    }

    // ----------------------------------------------------------------------------
    // HEAD and repository state

    pub fn head_info(&self) -> HeadInfo {
        let is_detached = self.repo.head_detached().unwrap_or(false);
        match self.repo.head() {
            Ok(head) => HeadInfo {
                branch: if is_detached { None } else { head.shorthand().ok().map(str::to_owned) },
                commit: head.target(),
                is_detached,
            },
            Err(_) => HeadInfo {
                branch: self.unborn_branch_name(),
                commit: None,
                is_detached: false,
            },
        }
    }

    /// Name of the branch HEAD will point at once the first commit is made.
    fn unborn_branch_name(&self) -> Option<String> {
        let head = self.repo.find_reference("HEAD").ok()?;
        let target = head.symbolic_target().ok().flatten()?;
        Some(target.trim_start_matches("refs/heads/").to_owned())
    }

    pub fn operation(&self) -> RepoOperation {
        match self.repo.state() {
            RepositoryState::Clean => RepoOperation::None,
            RepositoryState::Merge => RepoOperation::Merge,
            RepositoryState::Rebase
            | RepositoryState::RebaseInteractive
            | RepositoryState::RebaseMerge => RepoOperation::Rebase,
            RepositoryState::CherryPick | RepositoryState::CherryPickSequence => {
                RepoOperation::CherryPick
            }
            RepositoryState::Revert | RepositoryState::RevertSequence => RepoOperation::Revert,
            RepositoryState::Bisect => RepoOperation::Bisect,
            _ => RepoOperation::Other,
        }
    }

    fn head_commit(&self) -> Option<Commit<'_>> {
        self.repo.head().ok()?.peel_to_commit().ok()
    }

    fn head_tree(&self) -> Option<Tree<'_>> {
        self.head_commit()?.tree().ok()
    }

    // ----------------------------------------------------------------------------
    // Working tree status

    pub fn status(&self) -> Result<WorkingTreeStatus> {
        let mut options = StatusOptions::new();
        options
            .include_untracked(true)
            .recurse_untracked_dirs(true)
            .include_ignored(false)
            .renames_head_to_index(true)
            .renames_index_to_workdir(true);

        let mut result = WorkingTreeStatus::default();
        for entry in self.repo.statuses(Some(&mut options))?.iter() {
            let status = entry.status();
            let path = entry.path().unwrap_or_default().to_owned();

            if status.is_conflicted() {
                result.conflicted.push(FileChange {
                    path,
                    old_path: None,
                    kind: ChangeKind::Conflicted,
                });
                continue;
            }
            if let Some(kind) = staged_kind(status) {
                let old_path = entry
                    .head_to_index()
                    .and_then(|d| d.old_file().path().map(|p| p.to_string_lossy().into_owned()))
                    .filter(|old| *old != path);
                result.staged.push(FileChange { path: path.clone(), old_path, kind });
            }
            if let Some(kind) = unstaged_kind(status) {
                result.unstaged.push(FileChange { path, old_path: None, kind });
            }
        }
        Ok(result)
    }

    /// Diff of one working-tree file in the given change area.
    pub fn working_file_diff(&self, path: &str, area: ChangeArea) -> Result<FileDiff> {
        let mut options = single_path_options(path);
        let diff = match area {
            ChangeArea::Unstaged => self.repo.diff_index_to_workdir(None, Some(&mut options))?,
            ChangeArea::Staged => {
                let tree = self.head_tree();
                self.repo.diff_tree_to_index(tree.as_ref(), None, Some(&mut options))?
            }
        };
        let file = collect_file_diffs(&diff)?.into_iter().next();
        Ok(file.unwrap_or_else(|| empty_file_diff(path)))
    }

    /// Shows a conflicted file with its conflict markers highlighted.
    pub fn conflict_view(&self, path: &str) -> Result<FileDiff> {
        let content = fs::read(self.workdir.join(path))
            .with_context(|| format!("Could not read {path}"))?;
        let text = String::from_utf8_lossy(&content);
        let lines = text
            .lines()
            .enumerate()
            .map(|(i, line)| {
                let is_marker = ["<<<<<<<", "=======", ">>>>>>>", "|||||||"]
                    .iter()
                    .any(|m| line.starts_with(m));
                DiffLine {
                    kind: if is_marker { LineKind::Meta } else { LineKind::Context },
                    old_no: None,
                    new_no: Some(i as u32 + 1),
                    content: line.replace('\t', "    "),
                }
            })
            .collect();
        let mut file = empty_file_diff(path);
        file.kind = ChangeKind::Conflicted;
        file.hunks.push(Hunk {
            id: HunkId { old_start: 0, old_lines: 0, new_start: 1, new_lines: 0 },
            header: "Conflicted file — resolve the markers, then stage it".to_owned(),
            lines,
        });
        Ok(file)
    }

    // ----------------------------------------------------------------------------
    // Staging

    pub fn stage_path(&self, path: &str) -> Result<()> {
        let mut index = self.repo.index()?;
        if self.workdir.join(path).exists() {
            index.add_path(Path::new(path))?;
        } else {
            index.remove_path(Path::new(path))?;
        }
        index.write()?;
        Ok(())
    }

    pub fn stage_all(&self) -> Result<()> {
        let mut index = self.repo.index()?;
        index.add_all(["*"], IndexAddOption::DEFAULT, None)?;
        index.update_all(["*"], None)?;
        index.write()?;
        Ok(())
    }

    pub fn unstage_path(&self, path: &str) -> Result<()> {
        self.unstage_paths(&[path])
    }

    pub fn unstage_all(&self) -> Result<()> {
        let staged = self.status()?.staged;
        let mut paths: Vec<&str> = Vec::new();
        for change in &staged {
            paths.push(&change.path);
            if let Some(old) = &change.old_path {
                paths.push(old);
            }
        }
        self.unstage_paths(&paths)
    }

    fn unstage_paths(&self, paths: &[&str]) -> Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        match self.head_commit() {
            Some(head) => self.repo.reset_default(Some(head.as_object()), paths)?,
            None => {
                // No commits yet: unstaging means removing from the index.
                let mut index = self.repo.index()?;
                for path in paths {
                    index.remove_path(Path::new(path))?;
                }
                index.write()?;
            }
        }
        Ok(())
    }

    /// Throws away unstaged changes to a file. Untracked files are deleted.
    pub fn discard_path(&self, change: &FileChange) -> Result<()> {
        if change.kind == ChangeKind::Untracked {
            let full = self.workdir.join(&change.path);
            if full.is_dir() {
                fs::remove_dir_all(&full)?;
            } else {
                fs::remove_file(&full)?;
            }
            return Ok(());
        }
        let mut checkout = CheckoutBuilder::new();
        checkout.force().path(&change.path);
        self.repo.checkout_index(None, Some(&mut checkout))?;
        Ok(())
    }

    pub fn stage_hunk(&self, path: &str, hunk: HunkId) -> Result<()> {
        let mut options = single_path_options(path);
        let diff = self.repo.diff_index_to_workdir(None, Some(&mut options))?;
        self.apply_single_hunk(&diff, hunk, ApplyLocation::Index)
    }

    pub fn unstage_hunk(&self, path: &str, hunk: HunkId) -> Result<()> {
        let mut options = single_path_options(path);
        options.reverse(true);
        let tree = self.head_tree();
        let diff = self.repo.diff_tree_to_index(tree.as_ref(), None, Some(&mut options))?;
        self.apply_single_hunk(&diff, hunk.reversed(), ApplyLocation::Index)
    }

    pub fn discard_hunk(&self, path: &str, hunk: HunkId) -> Result<()> {
        let mut options = single_path_options(path);
        options.reverse(true);
        let diff = self.repo.diff_index_to_workdir(None, Some(&mut options))?;
        self.apply_single_hunk(&diff, hunk.reversed(), ApplyLocation::WorkDir)
    }

    fn apply_single_hunk(&self, diff: &Diff<'_>, target: HunkId, location: ApplyLocation) -> Result<()> {
        let mut found = false;
        let mut options = ApplyOptions::new();
        options.hunk_callback(|hunk| {
            let matches = hunk.is_some_and(|h| HunkId::of(&h) == target);
            found |= matches;
            matches
        });
        self.repo.apply(diff, location, Some(&mut options))?;
        drop(options);
        if !found {
            bail!("The hunk changed on disk; refresh and try again");
        }
        Ok(())
    }

    /// Appends a pattern to the repository's `.gitignore`.
    pub fn ignore_path(&self, pattern: &str) -> Result<()> {
        let gitignore = self.workdir.join(".gitignore");
        let needs_newline = fs::read(&gitignore)
            .map(|bytes| !bytes.is_empty() && !bytes.ends_with(b"\n"))
            .unwrap_or(false);
        let mut file = OpenOptions::new().create(true).append(true).open(&gitignore)?;
        if needs_newline {
            writeln!(file)?;
        }
        writeln!(file, "{pattern}")?;
        Ok(())
    }

    // ----------------------------------------------------------------------------
    // Committing

    pub fn commit(&mut self, message: &str, amend: bool) -> Result<Oid> {
        if message.trim().is_empty() {
            bail!("The commit message is empty");
        }
        if matches!(self.operation(), RepoOperation::Rebase) {
            bail!("A rebase is in progress: stage your fixes and press Continue instead");
        }
        // Collect merge parents first: reading them needs `&mut self.repo`.
        let mut merge_heads = Vec::new();
        if self.repo.state() == RepositoryState::Merge {
            self.repo.mergehead_foreach(|id| {
                merge_heads.push(*id);
                true
            })?;
        }

        let mut index = self.repo.index()?;
        if index.has_conflicts() {
            bail!("Resolve all conflicts before committing");
        }
        let tree = self.repo.find_tree(index.write_tree()?)?;
        let signature = self
            .repo
            .signature()
            .context("Set user.name and user.email in your Git config to commit")?;

        if amend {
            let head = self.head_commit().ok_or_else(|| anyhow!("There is no commit to amend"))?;
            let id = head.amend(Some("HEAD"), None, Some(&signature), None, Some(message), Some(&tree))?;
            return Ok(id);
        }

        let mut parent_ids: Vec<Oid> = self.head_commit().map(|c| c.id()).into_iter().collect();
        parent_ids.extend(merge_heads);
        let parents = parent_ids
            .iter()
            .map(|id| self.repo.find_commit(*id))
            .collect::<Result<Vec<_>, _>>()?;
        let parent_refs: Vec<&Commit<'_>> = parents.iter().collect();

        let id = self
            .repo
            .commit(Some("HEAD"), &signature, &signature, message, &tree, &parent_refs)?;
        // Finishing a merge, cherry-pick or revert by hand ends that operation.
        if self.repo.state() != RepositoryState::Clean {
            self.repo.cleanup_state()?;
        }
        Ok(id)
    }

    pub fn head_message(&self) -> Option<String> {
        self.head_commit()?.message().ok().map(str::to_owned)
    }

    /// The message git prepared for an in-progress merge, revert or cherry-pick.
    pub fn prepared_message(&self) -> Option<String> {
        fs::read_to_string(self.repo.path().join("MERGE_MSG")).ok()
    }

    // ----------------------------------------------------------------------------
    // Branches

    pub fn branches(&self) -> Result<Vec<BranchInfo>> {
        let mut result = Vec::new();
        for item in self.repo.branches(None)? {
            let (branch, branch_type) = item?;
            let Some(name) = branch.name()?.map(str::to_owned) else { continue };
            let is_remote = branch_type == BranchType::Remote;
            if is_remote && name.ends_with("/HEAD") {
                continue;
            }
            let target = branch.get().target();
            let upstream = branch.upstream().ok();
            let upstream_name = upstream
                .as_ref()
                .and_then(|u| u.name().ok().flatten().map(str::to_owned));
            let (ahead, behind) = match (target, upstream.and_then(|u| u.get().target())) {
                (Some(local), Some(remote)) => {
                    self.repo.graph_ahead_behind(local, remote).unwrap_or((0, 0))
                }
                _ => (0, 0),
            };
            result.push(BranchInfo {
                name,
                is_remote,
                is_head: branch.is_head(),
                target,
                upstream: upstream_name,
                ahead,
                behind,
            });
        }
        result.sort_by_key(|b| b.name.to_lowercase());
        Ok(result)
    }

    pub fn checkout_branch(&self, name: &str) -> Result<()> {
        let branch = self.repo.find_branch(name, BranchType::Local)?;
        let refname = branch.get().name()?.to_owned();
        let target = branch.get().peel(ObjectType::Commit)?;
        self.repo
            .checkout_tree(&target, Some(CheckoutBuilder::new().safe()))
            .context("Checkout would overwrite local changes; commit or stash them first")?;
        self.repo.set_head(&refname)?;
        Ok(())
    }

    /// Checks out a remote branch by creating (or reusing) a local tracking branch.
    pub fn checkout_remote_branch(&self, remote_branch: &str) -> Result<String> {
        let local_name = remote_branch
            .split_once('/')
            .map(|(_, rest)| rest)
            .unwrap_or(remote_branch)
            .to_owned();
        if self.repo.find_branch(&local_name, BranchType::Local).is_err() {
            let remote = self.repo.find_branch(remote_branch, BranchType::Remote)?;
            let commit = remote.get().peel_to_commit()?;
            let mut local = self.repo.branch(&local_name, &commit, false)?;
            local.set_upstream(Some(remote_branch))?;
        }
        self.checkout_branch(&local_name)?;
        Ok(local_name)
    }

    pub fn checkout_commit(&self, id: Oid) -> Result<()> {
        let commit = self.repo.find_commit(id)?;
        self.repo
            .checkout_tree(commit.as_object(), Some(CheckoutBuilder::new().safe()))
            .context("Checkout would overwrite local changes; commit or stash them first")?;
        self.repo.set_head_detached(id)?;
        Ok(())
    }

    /// Creates a branch at `start` (HEAD when `None`), optionally switching to it.
    pub fn create_branch(&self, name: &str, start: Option<Oid>, checkout: bool) -> Result<()> {
        let commit = match start {
            Some(id) => self.repo.find_commit(id)?,
            None => self
                .head_commit()
                .ok_or_else(|| anyhow!("Make a first commit before creating branches"))?,
        };
        self.repo.branch(name, &commit, false)?;
        if checkout {
            self.checkout_branch(name)?;
        }
        Ok(())
    }

    pub fn rename_branch(&self, old: &str, new: &str) -> Result<()> {
        let mut branch = self.repo.find_branch(old, BranchType::Local)?;
        branch.rename(new, false)?;
        Ok(())
    }

    pub fn delete_branch(&self, name: &str) -> Result<()> {
        let mut branch = self.repo.find_branch(name, BranchType::Local)?;
        if branch.is_head() {
            bail!("Cannot delete the branch you are on");
        }
        branch.delete()?;
        Ok(())
    }

    pub fn set_upstream(&self, branch: &str, upstream: Option<&str>) -> Result<()> {
        let mut branch = self.repo.find_branch(branch, BranchType::Local)?;
        branch.set_upstream(upstream)?;
        Ok(())
    }

    /// The branch work is usually merged into: the remote's `HEAD` branch
    /// (e.g. `origin/main`), else the first of `main`/`master` that exists.
    pub fn default_branch(&self) -> Option<String> {
        for remote in ["origin", "upstream"] {
            if let Ok(reference) = self.repo.find_reference(&format!("refs/remotes/{remote}/HEAD"))
                && let Ok(resolved) = reference.resolve()
                && let Ok(name) = resolved.shorthand()
            {
                return Some(name.to_owned());
            }
        }
        ["origin/main", "origin/master", "main", "master"]
            .into_iter()
            .find(|name| self.repo.revparse_single(name).is_ok())
            .map(str::to_owned)
    }

    /// Commit a branch, tag or revision name points at.
    pub fn resolve_commit(&self, name: &str) -> Result<Oid> {
        let object = self.repo.revparse_single(name).with_context(|| format!("Unknown revision '{name}'"))?;
        Ok(object.peel_to_commit()?.id())
    }

    /// What `head` would bring into `base`, like a pull request: the files
    /// changed since their merge base, and the commits on `head` only.
    pub fn compare(&self, base: &str, head: &str) -> Result<Comparison> {
        let base_id = self.resolve_commit(base)?;
        let head_id = self.resolve_commit(head)?;
        let merge_base = self.repo.merge_base(base_id, head_id).ok();
        let old_tree = merge_base.map(|id| self.repo.find_commit(id)?.tree()).transpose()?;
        let new_tree = self.repo.find_commit(head_id)?.tree()?;
        let mut diff = self.repo.diff_tree_to_tree(old_tree.as_ref(), Some(&new_tree), Some(&mut DiffOptions::new()))?;
        diff.find_similar(Some(DiffFindOptions::new().renames(true)))?;

        let mut walk = self.repo.revwalk()?;
        walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME)?;
        walk.push(head_id)?;
        walk.hide(base_id)?;
        let commits = walk
            .take(COMPARE_COMMIT_LIMIT)
            .map(|id| Ok(commit_info(&self.repo.find_commit(id?)?)))
            .collect::<Result<Vec<_>>>()?;
        Ok(Comparison { files: collect_file_diffs(&diff)?, commits })
    }

    // ----------------------------------------------------------------------------
    // History

    /// Walks history newest-first. With `all_refs`, includes every branch and tag.
    pub fn commits(&self, limit: usize, all_refs: bool) -> Result<Vec<CommitInfo>> {
        let mut walk = self.repo.revwalk()?;
        walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME)?;
        if all_refs {
            walk.push_glob("refs/heads")?;
            walk.push_glob("refs/remotes")?;
            walk.push_glob("refs/tags")?;
        }
        if self.head_commit().is_some() {
            walk.push_head()?;
        }

        let mut commits = Vec::new();
        for id in walk.take(limit) {
            commits.push(commit_info(&self.repo.find_commit(id?)?));
        }
        Ok(commits)
    }

    pub fn commit_info(&self, id: Oid) -> Result<CommitInfo> {
        Ok(commit_info(&self.repo.find_commit(id)?))
    }

    /// Files changed by a commit, compared with its first parent.
    pub fn commit_diff(&self, id: Oid) -> Result<Vec<FileDiff>> {
        let commit = self.repo.find_commit(id)?;
        let tree = commit.tree()?;
        let parent_tree = commit.parents().next().map(|p| p.tree()).transpose()?;
        let mut diff = self
            .repo
            .diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), Some(&mut DiffOptions::new()))?;
        diff.find_similar(Some(DiffFindOptions::new().renames(true)))?;
        collect_file_diffs(&diff)
    }

    /// Branch and tag names grouped by the commit they point at.
    pub fn ref_labels(&self) -> Result<HashMap<Oid, Vec<RefLabel>>> {
        let mut labels: HashMap<Oid, Vec<RefLabel>> = HashMap::new();
        let head = self.head_info();
        if head.is_detached
            && let Some(id) = head.commit
        {
            labels.entry(id).or_default().push(RefLabel { name: "HEAD".into(), kind: RefLabelKind::Head });
        }
        for reference in self.repo.references()? {
            let reference = reference?;
            let Ok(shorthand) = reference.shorthand().map(str::to_owned) else { continue };
            let kind = if reference.is_branch() {
                RefLabelKind::LocalBranch
            } else if reference.is_remote() {
                if shorthand.ends_with("/HEAD") {
                    continue;
                }
                RefLabelKind::RemoteBranch
            } else if reference.is_tag() {
                RefLabelKind::Tag
            } else {
                continue;
            };
            let Ok(commit) = reference.peel_to_commit() else { continue };
            labels.entry(commit.id()).or_default().push(RefLabel { name: shorthand, kind });
        }
        Ok(labels)
    }

    pub fn reset(&self, id: Oid, mode: ResetMode) -> Result<()> {
        let commit = self.repo.find_commit(id)?;
        let reset_type = match mode {
            ResetMode::Soft => ResetType::Soft,
            ResetMode::Mixed => ResetType::Mixed,
            ResetMode::Hard => ResetType::Hard,
        };
        self.repo.reset(commit.as_object(), reset_type, None)?;
        Ok(())
    }

    pub fn blame(&self, path: &str) -> Result<Vec<BlameLine>> {
        let blame = self.repo.blame_file(Path::new(path), None)?;
        // Blame describes the committed file, so show HEAD's text for line numbers to match.
        let tree = self.head_tree().ok_or_else(|| anyhow!("There are no commits to blame yet"))?;
        let blob = tree.get_path(Path::new(path))?.to_object(&self.repo)?.peel_to_blob()?;
        let content = blob.content().to_vec();
        let text = String::from_utf8_lossy(&content);
        let mut commit_cache: HashMap<Oid, (String, i64)> = HashMap::new();

        let mut lines = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let Some(hunk) = blame.get_line(i + 1) else { continue };
            let commit_id = hunk.final_commit_id();
            let (author, time) = commit_cache
                .entry(commit_id)
                .or_insert_with(|| {
                    let signature = hunk.final_signature();
                    let author = signature
                        .as_ref()
                        .and_then(|s| s.name().ok().map(str::to_owned))
                        .unwrap_or_else(|| "Not committed".to_owned());
                    let time = signature.map(|s| s.when().seconds()).unwrap_or(0);
                    (author, time)
                })
                .clone();
            lines.push(BlameLine {
                line_no: i + 1,
                content: line.replace('\t', "    "),
                commit: commit_id,
                author,
                time,
            });
        }
        Ok(lines)
    }

    // ----------------------------------------------------------------------------
    // Tags

    pub fn tags(&self) -> Result<Vec<TagInfo>> {
        let mut tags = Vec::new();
        for name in self.repo.tag_names(None)?.iter().flatten().flatten() {
            let reference = self.repo.find_reference(&format!("refs/tags/{name}"))?;
            let message = reference
                .peel_to_tag()
                .ok()
                .and_then(|t| t.message().ok().flatten().map(|m| m.trim().to_owned()));
            let Ok(commit) = reference.peel_to_commit() else { continue };
            tags.push(TagInfo { name: name.to_owned(), target: commit.id(), message });
        }
        tags.sort_by(|a, b| b.name.cmp(&a.name));
        Ok(tags)
    }

    /// Creates an annotated tag when `message` is given, otherwise a lightweight one.
    pub fn create_tag(&self, name: &str, target: Oid, message: Option<&str>) -> Result<()> {
        let object = self.repo.find_object(target, None)?;
        match message.filter(|m| !m.trim().is_empty()) {
            Some(message) => {
                let signature = self.repo.signature()?;
                self.repo.tag(name, &object, &signature, message, false)?;
            }
            None => {
                self.repo.tag_lightweight(name, &object, false)?;
            }
        }
        Ok(())
    }

    pub fn delete_tag(&self, name: &str) -> Result<()> {
        self.repo.tag_delete(name)?;
        Ok(())
    }

    // ----------------------------------------------------------------------------
    // Stashes

    pub fn stashes(&mut self) -> Result<Vec<StashInfo>> {
        let mut stashes = Vec::new();
        self.repo.stash_foreach(|index, message, id| {
            stashes.push(StashInfo { index, message: message.to_owned(), id: *id });
            true
        })?;
        Ok(stashes)
    }

    pub fn stash_save(&mut self, message: &str, include_untracked: bool) -> Result<()> {
        let signature = self.repo.signature()?;
        let mut flags = git2::StashFlags::DEFAULT;
        if include_untracked {
            flags |= git2::StashFlags::INCLUDE_UNTRACKED;
        }
        let message = (!message.trim().is_empty()).then_some(message);
        self.repo.stash_save(&signature, message.unwrap_or("WIP"), Some(flags))?;
        Ok(())
    }

    pub fn stash_apply(&mut self, index: usize) -> Result<()> {
        self.repo.stash_apply(index, None)?;
        Ok(())
    }

    pub fn stash_pop(&mut self, index: usize) -> Result<()> {
        self.repo.stash_pop(index, None)?;
        Ok(())
    }

    pub fn stash_drop(&mut self, index: usize) -> Result<()> {
        self.repo.stash_drop(index)?;
        Ok(())
    }

    // ----------------------------------------------------------------------------
    // Remotes

    pub fn remotes(&self) -> Result<Vec<RemoteInfo>> {
        let mut remotes = Vec::new();
        for name in self.repo.remotes()?.iter().flatten().flatten() {
            let remote = self.repo.find_remote(name)?;
            remotes.push(RemoteInfo {
                name: name.to_owned(),
                url: remote.url().unwrap_or_default().to_owned(),
            });
        }
        Ok(remotes)
    }

    pub fn add_remote(&self, name: &str, url: &str) -> Result<()> {
        self.repo.remote(name, url)?;
        Ok(())
    }

    pub fn remove_remote(&self, name: &str) -> Result<()> {
        self.repo.remote_delete(name)?;
        Ok(())
    }
}

// ----------------------------------------------------------------------------
// Helpers

fn staged_kind(status: Status) -> Option<ChangeKind> {
    if status.is_index_new() {
        Some(ChangeKind::Added)
    } else if status.is_index_modified() {
        Some(ChangeKind::Modified)
    } else if status.is_index_deleted() {
        Some(ChangeKind::Deleted)
    } else if status.is_index_renamed() {
        Some(ChangeKind::Renamed)
    } else if status.is_index_typechange() {
        Some(ChangeKind::TypeChanged)
    } else {
        None
    }
}

fn unstaged_kind(status: Status) -> Option<ChangeKind> {
    if status.is_wt_new() {
        Some(ChangeKind::Untracked)
    } else if status.is_wt_modified() {
        Some(ChangeKind::Modified)
    } else if status.is_wt_deleted() {
        Some(ChangeKind::Deleted)
    } else if status.is_wt_renamed() {
        Some(ChangeKind::Renamed)
    } else if status.is_wt_typechange() {
        Some(ChangeKind::TypeChanged)
    } else {
        None
    }
}

/// Diff options restricted to exactly one path, untracked content included.
fn single_path_options(path: &str) -> DiffOptions {
    let mut options = DiffOptions::new();
    options
        .pathspec(path)
        .disable_pathspec_match(true)
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .show_untracked_content(true);
    options
}

fn empty_file_diff(path: &str) -> FileDiff {
    FileDiff {
        path: path.to_owned(),
        old_path: None,
        kind: ChangeKind::Modified,
        hunks: Vec::new(),
        is_binary: false,
        additions: 0,
        deletions: 0,
    }
}

fn commit_info(commit: &Commit<'_>) -> CommitInfo {
    let author = commit.author();
    let committer = commit.committer();
    CommitInfo {
        id: commit.id(),
        short_id: short_oid(commit.id()),
        summary: commit.summary().ok().flatten().unwrap_or_default().to_owned(),
        message: commit.message().unwrap_or_default().to_owned(),
        author_name: author.name().unwrap_or_default().to_owned(),
        author_email: author.email().unwrap_or_default().to_owned(),
        committer_name: committer.name().unwrap_or_default().to_owned(),
        time: author.when().seconds(),
        parents: commit.parent_ids().collect(),
    }
}
