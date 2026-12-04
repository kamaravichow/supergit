//! Runs slow work (network operations, clone) off the UI thread.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use crate::git::cli::GitCommand;

/// What to do once a background job finishes successfully.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnSuccess {
    /// Reload the current repository.
    Refresh,
    /// Open the repository at the job's working directory target (used by clone).
    OpenRepository,
}

pub struct JobResult {
    pub label: String,
    pub command: String,
    pub result: Result<String, String>,
    pub on_success: OnSuccess,
    pub open_path: Option<PathBuf>,
}

pub struct JobRunner {
    sender: Sender<JobResult>,
    receiver: Receiver<JobResult>,
    running: Vec<String>,
}

impl JobRunner {
    pub fn new() -> Self {
        let (sender, receiver) = channel();
        Self { sender, receiver, running: Vec::new() }
    }

    pub fn is_busy(&self) -> bool {
        !self.running.is_empty()
    }

    pub fn running_labels(&self) -> &[String] {
        &self.running
    }

    /// Starts a git command on a background thread and wakes the UI when it ends.
    pub fn spawn(
        &mut self,
        ctx: &egui::Context,
        label: impl Into<String>,
        command: GitCommand,
        on_success: OnSuccess,
        open_path: Option<PathBuf>,
    ) {
        let label = label.into();
        self.running.push(label.clone());
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = command.run().map_err(|e| e.to_string());
            let _ = sender.send(JobResult {
                label,
                command: command.display(),
                result,
                on_success,
                open_path,
            });
            ctx.request_repaint();
        });
    }

    /// Collects results of jobs that have finished since the last call.
    pub fn poll(&mut self) -> Vec<JobResult> {
        let finished: Vec<JobResult> = self.receiver.try_iter().collect();
        for job in &finished {
            if let Some(pos) = self.running.iter().position(|l| *l == job.label) {
                self.running.remove(pos);
            }
        }
        finished
    }
}
