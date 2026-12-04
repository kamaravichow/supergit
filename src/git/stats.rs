//! Computes per-commit change sizes (files, insertions, deletions) on a
//! background thread, so the commit graph can show them without blocking.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use git2::{Commit, DiffOptions, Oid, Repository};

use super::models::CommitStats;

/// How many results the worker gathers before handing them to the UI.
const BATCH_SIZE: usize = 24;

type Batch = Vec<(Oid, CommitStats)>;

/// Cache of commit stats plus the worker filling it.
#[derive(Default)]
pub struct StatsCache {
    stats: HashMap<Oid, CommitStats>,
    pending: Option<Receiver<Batch>>,
}

impl StatsCache {
    pub fn get(&self, id: &Oid) -> Option<&CommitStats> {
        self.stats.get(id)
    }

    pub fn is_loading(&self) -> bool {
        self.pending.is_some()
    }

    /// Starts computing stats for the commits not cached yet, in the given order.
    /// Any previous worker stops at its next batch because its receiver is dropped.
    pub fn request(&mut self, git_dir: PathBuf, ids: impl IntoIterator<Item = Oid>) {
        let missing: Vec<Oid> = ids.into_iter().filter(|id| !self.stats.contains_key(id)).collect();
        self.pending = (!missing.is_empty()).then(|| spawn_worker(git_dir, missing));
    }

    /// Moves finished results into the cache.
    pub fn poll(&mut self) {
        let Some(receiver) = &self.pending else { return };
        loop {
            match receiver.try_recv() {
                Ok(batch) => self.stats.extend(batch),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    return;
                }
            }
        }
    }
}

fn spawn_worker(git_dir: PathBuf, ids: Vec<Oid>) -> Receiver<Batch> {
    let (sender, receiver) = channel();
    thread::spawn(move || {
        let Ok(repo) = Repository::open(&git_dir) else { return };
        for chunk in ids.chunks(BATCH_SIZE) {
            let batch: Batch = chunk
                .iter()
                .filter_map(|&id| commit_stats(&repo, id).map(|stats| (id, stats)))
                .collect();
            if sender.send(batch).is_err() {
                return;
            }
        }
    });
    receiver
}

/// Diff stats of a commit against its first parent (or the empty tree).
fn commit_stats(repo: &Repository, id: Oid) -> Option<CommitStats> {
    let commit = repo.find_commit(id).ok()?;
    let tree = commit.tree().ok()?;
    let parent_tree = first_parent(&commit).and_then(|p| p.tree().ok());
    let diff = repo
        .diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), Some(&mut DiffOptions::new()))
        .ok()?;
    let stats = diff.stats().ok()?;
    Some(CommitStats {
        files: stats.files_changed(),
        insertions: stats.insertions(),
        deletions: stats.deletions(),
    })
}

fn first_parent<'r>(commit: &Commit<'r>) -> Option<Commit<'r>> {
    commit.parents().next()
}
