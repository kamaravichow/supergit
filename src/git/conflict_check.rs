//! Predicts merge conflicts between the current branch and the branches it
//! will eventually be merged with (its upstream and the default branch), by
//! merging them in memory on a background thread. Nothing on disk changes.

use std::path::{Path, PathBuf};

use git2::{MergeOptions, Oid, Repository};

use crate::background::Task;

/// A branch the current branch could be merged with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeTarget {
    pub name: String,
    pub id: Oid,
}

/// Files that would conflict if `branch` and `target` were merged.
#[derive(Debug, Clone)]
pub struct ConflictPrediction {
    pub branch: String,
    pub target: String,
    pub files: Vec<String>,
}

/// What a check was run for; a new check only starts when this changes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CheckKey {
    head: Oid,
    branch: String,
    targets: Vec<MergeTarget>,
}

#[derive(Default)]
pub struct ConflictCheck {
    key: Option<CheckKey>,
    task: Task<Vec<ConflictPrediction>>,
    predictions: Vec<ConflictPrediction>,
}

impl ConflictCheck {
    /// Predictions with at least one conflicting file, most important first.
    pub fn predictions(&self) -> &[ConflictPrediction] {
        &self.predictions
    }

    pub fn is_running(&self) -> bool {
        self.task.is_running()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Starts a check unless one already ran for the same commits.
    pub fn request(&mut self, git_dir: &Path, head: Oid, branch: &str, targets: Vec<MergeTarget>) {
        let key = CheckKey { head, branch: branch.to_owned(), targets };
        if self.key.as_ref() == Some(&key) {
            return;
        }
        if key.targets.is_empty() {
            self.clear();
            return;
        }
        let git_dir = git_dir.to_path_buf();
        let job = key.clone();
        self.task.spawn(move || predict(&git_dir, &job));
        self.key = Some(key);
    }

    pub fn poll(&mut self) {
        if let Some(predictions) = self.task.poll() {
            self.predictions = predictions;
        }
    }
}

fn predict(git_dir: &PathBuf, key: &CheckKey) -> Vec<ConflictPrediction> {
    let Ok(repo) = Repository::open(git_dir) else { return Vec::new() };
    key.targets
        .iter()
        .filter_map(|target| {
            let files = conflicting_files(&repo, key.head, target.id)?;
            (!files.is_empty()).then(|| ConflictPrediction {
                branch: key.branch.clone(),
                target: target.name.clone(),
                files,
            })
        })
        .collect()
}

fn conflicting_files(repo: &Repository, ours: Oid, theirs: Oid) -> Option<Vec<String>> {
    if ours == theirs || repo.graph_descendant_of(ours, theirs).ok()? {
        return Some(Vec::new());
    }
    let ours = repo.find_commit(ours).ok()?;
    let theirs = repo.find_commit(theirs).ok()?;
    let index = repo.merge_commits(&ours, &theirs, Some(&MergeOptions::new())).ok()?;
    if !index.has_conflicts() {
        return Some(Vec::new());
    }
    let mut files: Vec<String> = index
        .conflicts()
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|c| c.our.or(c.their).or(c.ancestor))
        .map(|entry| String::from_utf8_lossy(&entry.path).into_owned())
        .collect();
    files.sort();
    files.dedup();
    Some(files)
}
