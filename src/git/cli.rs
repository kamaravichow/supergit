//! Operations delegated to the system `git` executable.
//!
//! Network operations (clone, fetch, pull, push) and multi-step operations that
//! may stop on conflicts (merge, rebase, cherry-pick, revert) run through the
//! CLI. That way the user's SSH agent, credential helpers, hooks and config all
//! apply exactly as they do in a terminal.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

/// A `git` invocation, described before it runs so it can be shown to the user
/// and executed on a background thread.
#[derive(Debug, Clone)]
pub struct GitCommand {
    pub cwd: PathBuf,
    pub args: Vec<String>,
}

impl GitCommand {
    pub fn new(cwd: &Path, args: &[&str]) -> Self {
        Self { cwd: cwd.to_path_buf(), args: args.iter().map(|a| (*a).to_owned()).collect() }
    }

    pub fn display(&self) -> String {
        format!("git {}", self.args.join(" "))
    }

    /// Runs the command and returns its combined output. Fails when git exits
    /// non-zero, with the output as the error message.
    pub fn run(&self) -> Result<String> {
        let output = Command::new("git")
            .args(&self.args)
            .current_dir(&self.cwd)
            // Never block on an interactive prompt the user cannot see.
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_EDITOR", "true")
            .output()
            .context("Could not run `git`. Is Git installed and on your PATH?")?;

        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !stderr.trim().is_empty() {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&stderr);
        }
        if !output.status.success() {
            bail!("{}", if text.trim().is_empty() { "git exited with an error".to_owned() } else { text });
        }
        Ok(text)
    }
}

pub fn clone(url: &str, destination: &Path) -> GitCommand {
    let parent = destination.parent().unwrap_or(Path::new("."));
    let target = destination.to_string_lossy();
    GitCommand::new(parent, &["clone", "--progress", url, &target])
}

pub fn fetch_all(repo: &Path) -> GitCommand {
    GitCommand::new(repo, &["fetch", "--all", "--prune", "--tags"])
}

pub fn pull(repo: &Path, rebase: bool) -> GitCommand {
    let mode = if rebase { "--rebase" } else { "--no-rebase" };
    GitCommand::new(repo, &["pull", mode, "--no-edit"])
}

/// Pushes the current branch. When it has no upstream yet, publishes it to
/// `remote` and sets the upstream.
pub fn push(repo: &Path, branch: &str, remote: &str, has_upstream: bool, force: bool) -> GitCommand {
    let mut args = vec!["push"];
    if force {
        args.push("--force-with-lease");
    }
    if !has_upstream {
        args.extend(["--set-upstream", remote, branch]);
    }
    GitCommand::new(repo, &args)
}

pub fn push_tag(repo: &Path, remote: &str, tag: &str) -> GitCommand {
    GitCommand::new(repo, &["push", remote, &format!("refs/tags/{tag}")])
}

pub fn delete_remote_branch(repo: &Path, remote_branch: &str) -> Result<GitCommand> {
    let Some((remote, branch)) = remote_branch.split_once('/') else {
        bail!("'{remote_branch}' is not a remote branch name");
    };
    Ok(GitCommand::new(repo, &["push", remote, "--delete", branch]))
}

pub fn merge(repo: &Path, branch: &str) -> GitCommand {
    GitCommand::new(repo, &["merge", "--no-edit", branch])
}

pub fn rebase(repo: &Path, onto: &str) -> GitCommand {
    GitCommand::new(repo, &["rebase", onto])
}

pub fn cherry_pick(repo: &Path, commit: &str) -> GitCommand {
    GitCommand::new(repo, &["cherry-pick", commit])
}

pub fn revert(repo: &Path, commit: &str) -> GitCommand {
    GitCommand::new(repo, &["revert", "--no-edit", commit])
}

/// `git <operation> --abort`, e.g. for `merge` or `rebase`.
pub fn abort(repo: &Path, operation: &str) -> GitCommand {
    GitCommand::new(repo, &[operation, "--abort"])
}

/// `git <operation> --continue`, used to resume a rebase, cherry-pick or revert.
pub fn continue_operation(repo: &Path, operation: &str) -> GitCommand {
    GitCommand::new(repo, &[operation, "--continue"])
}

/// Resolves a conflicted file by taking one side wholesale.
pub fn checkout_side(repo: &Path, path: &str, ours: bool) -> GitCommand {
    let side = if ours { "--ours" } else { "--theirs" };
    GitCommand::new(repo, &["checkout", side, "--", path])
}

/// Last commit touching `path`: `<unix time>\t<author>\t<summary>`.
pub fn last_commit_for(repo: &Path, path: &str) -> GitCommand {
    GitCommand::new(repo, &["log", "-1", "--format=%ct%x09%an%x09%s", "--", path])
}

/// Times of commits that added `path` (oldest last).
pub fn creation_times_for(repo: &Path, path: &str) -> GitCommand {
    GitCommand::new(repo, &["log", "--diff-filter=A", "--format=%ct", "--", path])
}
