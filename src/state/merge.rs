//! An in-progress resolution of one conflicted file in the merge tool.

use std::path::Path;

use anyhow::{Context, Result};

use crate::git::conflicts::{Choice, ConflictFile, Segment};

/// Where a line of the merge output came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Common,
    Ours(usize),
    Theirs(usize),
    /// Still shows conflict markers for this conflict.
    Unresolved(usize),
}

pub struct MergeSession {
    pub path: String,
    pub file: ConflictFile,
    /// One choice per conflict, in file order.
    pub choices: Vec<Choice>,
    /// The conflict the navigation is on.
    pub current: usize,
    /// Hand edits to the output; once set, choices no longer change it.
    pub edited: Option<String>,
    /// Ask the panes to scroll to `current` on the next frame.
    pub scroll_to_current: bool,
}

impl MergeSession {
    /// Reads `path` and parses its conflict markers. `Ok(None)` when the file
    /// has no markers to resolve (e.g. a delete/modify conflict).
    pub fn load(workdir: &Path, path: &str) -> Result<Option<Self>> {
        let bytes = std::fs::read(workdir.join(path)).with_context(|| format!("Could not read {path}"))?;
        let text = String::from_utf8_lossy(&bytes);
        Ok(ConflictFile::parse(&text).map(|file| Self {
            path: path.to_owned(),
            choices: vec![Choice::default(); file.conflict_count()],
            file,
            current: 0,
            edited: None,
            scroll_to_current: true,
        }))
    }

    pub fn conflict_count(&self) -> usize {
        self.choices.len()
    }

    pub fn unresolved_count(&self) -> usize {
        self.choices.iter().filter(|c| !c.is_resolved()).count()
    }

    /// Ready to save: every conflict has a choice, or the output was edited by hand.
    pub fn is_complete(&self) -> bool {
        self.edited.is_some() || self.unresolved_count() == 0
    }

    pub fn output_text(&self) -> String {
        self.edited.clone().unwrap_or_else(|| self.file.compose(&self.choices))
    }

    /// Output lines tagged with their source, for display.
    pub fn output_lines(&self) -> Vec<(String, Origin)> {
        if let Some(edited) = &self.edited {
            return edited.lines().map(|l| (l.to_owned(), Origin::Common)).collect();
        }
        let mut lines = Vec::new();
        let mut index = 0;
        for segment in &self.file.segments {
            match segment {
                Segment::Common(common) => lines.extend(common.iter().map(|l| (l.clone(), Origin::Common))),
                Segment::Conflict(block) => {
                    let choice = self.choices[index];
                    if choice.is_resolved() {
                        if choice.ours {
                            lines.extend(block.ours.iter().map(|l| (l.clone(), Origin::Ours(index))));
                        }
                        if choice.theirs {
                            lines.extend(block.theirs.iter().map(|l| (l.clone(), Origin::Theirs(index))));
                        }
                    } else {
                        lines.push((format!("<<<<<<< {}", self.file.ours_label), Origin::Unresolved(index)));
                        lines.extend(block.ours.iter().map(|l| (l.clone(), Origin::Unresolved(index))));
                        lines.push(("=======".to_owned(), Origin::Unresolved(index)));
                        lines.extend(block.theirs.iter().map(|l| (l.clone(), Origin::Unresolved(index))));
                        lines.push((format!(">>>>>>> {}", self.file.theirs_label), Origin::Unresolved(index)));
                    }
                    index += 1;
                }
            }
        }
        lines
    }

    /// Toggles taking one side of a conflict and makes it the current one.
    pub fn toggle(&mut self, conflict: usize, ours: bool) {
        let Some(choice) = self.choices.get_mut(conflict) else { return };
        if ours {
            choice.ours = !choice.ours;
        } else {
            choice.theirs = !choice.theirs;
        }
        self.current = conflict;
    }

    /// Takes one side for every conflict.
    pub fn take_all(&mut self, ours: bool) {
        self.choices.fill(Choice { ours, theirs: !ours });
    }

    /// Moves to the next (`forward`) or previous conflict, wrapping around.
    pub fn step(&mut self, forward: bool) {
        let count = self.conflict_count();
        if count == 0 {
            return;
        }
        self.current = if forward { (self.current + 1) % count } else { (self.current + count - 1) % count };
        self.scroll_to_current = true;
    }

    /// Starts hand-editing from the current composed output.
    pub fn begin_editing(&mut self) {
        if self.edited.is_none() {
            self.edited = Some(self.file.compose(&self.choices));
        }
    }

    pub fn discard_edits(&mut self) {
        self.edited = None;
    }
}
