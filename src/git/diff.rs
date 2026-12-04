//! Diff model: a git2 diff converted into owned hunks and lines for display.

use anyhow::Result;
use git2::{Delta, Diff, DiffLineType, Patch};

use super::models::ChangeKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Context,
    Added,
    Removed,
    /// "\ No newline at end of file" markers.
    Meta,
}

#[derive(Debug, Clone)]
pub struct DiffLine {
    pub kind: LineKind,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
    pub content: String,
}

/// Identifies a hunk by its line ranges, so the same hunk can be found again
/// in a freshly computed (possibly reversed) diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HunkId {
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
}

impl HunkId {
    pub fn of(hunk: &git2::DiffHunk<'_>) -> Self {
        Self {
            old_start: hunk.old_start(),
            old_lines: hunk.old_lines(),
            new_start: hunk.new_start(),
            new_lines: hunk.new_lines(),
        }
    }

    /// The id this hunk has in a diff computed in the opposite direction.
    pub fn reversed(self) -> Self {
        Self {
            old_start: self.new_start,
            old_lines: self.new_lines,
            new_start: self.old_start,
            new_lines: self.old_lines,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Hunk {
    pub id: HunkId,
    /// The `@@ -a,b +c,d @@ context` header line.
    pub header: String,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone)]
pub struct FileDiff {
    pub path: String,
    pub old_path: Option<String>,
    pub kind: ChangeKind,
    pub hunks: Vec<Hunk>,
    pub is_binary: bool,
    pub additions: usize,
    pub deletions: usize,
}

impl FileDiff {
    pub fn is_empty(&self) -> bool {
        self.hunks.is_empty() && !self.is_binary
    }
}

/// One row of a side-by-side diff: the old line on the left, the new on the right.
#[derive(Debug, Clone, Copy)]
pub struct SplitRow<'a> {
    pub left: Option<&'a DiffLine>,
    pub right: Option<&'a DiffLine>,
}

/// Pairs removed and added lines of a hunk so they can be shown next to each other.
pub fn split_rows(hunk: &Hunk) -> Vec<SplitRow<'_>> {
    let mut rows = Vec::with_capacity(hunk.lines.len());
    let mut removed: Vec<&DiffLine> = Vec::new();
    let mut added: Vec<&DiffLine> = Vec::new();

    let flush = |rows: &mut Vec<SplitRow<'_>>, removed: &mut Vec<&DiffLine>, added: &mut Vec<&DiffLine>| {
        let count = removed.len().max(added.len());
        for i in 0..count {
            rows.push(SplitRow { left: removed.get(i).copied(), right: added.get(i).copied() });
        }
        removed.clear();
        added.clear();
    };

    for line in &hunk.lines {
        match line.kind {
            LineKind::Removed => {
                // A removal after additions starts a new change block.
                if !added.is_empty() {
                    flush(&mut rows, &mut removed, &mut added);
                }
                removed.push(line);
            }
            LineKind::Added => added.push(line),
            LineKind::Context | LineKind::Meta => {
                flush(&mut rows, &mut removed, &mut added);
                rows.push(SplitRow { left: Some(line), right: Some(line) });
            }
        }
    }
    flush(&mut rows, &mut removed, &mut added);
    rows
}

/// Converts every file in a git2 diff into a [`FileDiff`].
pub fn collect_file_diffs(diff: &Diff<'_>) -> Result<Vec<FileDiff>> {
    let mut files = Vec::with_capacity(diff.deltas().len());
    for index in 0..diff.deltas().len() {
        files.push(file_diff_at(diff, index)?);
    }
    Ok(files)
}

fn file_diff_at(diff: &Diff<'_>, index: usize) -> Result<FileDiff> {
    let delta = diff.get_delta(index).expect("delta index within bounds");
    let new_path = path_string(delta.new_file().path());
    let old_path = path_string(delta.old_file().path());
    let path = if new_path.is_empty() { old_path.clone() } else { new_path };
    let kind = change_kind_of(delta.status());

    let mut file = FileDiff {
        old_path: (kind == ChangeKind::Renamed && old_path != path).then_some(old_path),
        path,
        kind,
        hunks: Vec::new(),
        is_binary: delta.flags().is_binary(),
        additions: 0,
        deletions: 0,
    };

    let Some(patch) = Patch::from_diff(diff, index)? else {
        // libgit2 yields no patch for binary or unchanged entries.
        file.is_binary = file.is_binary || kind != ChangeKind::Renamed;
        return Ok(file);
    };

    for hunk_idx in 0..patch.num_hunks() {
        let (raw_hunk, line_count) = patch.hunk(hunk_idx)?;
        let mut hunk = Hunk {
            id: HunkId::of(&raw_hunk),
            header: String::from_utf8_lossy(raw_hunk.header()).trim_end().to_owned(),
            lines: Vec::with_capacity(line_count),
        };
        for line_idx in 0..line_count {
            let raw = patch.line_in_hunk(hunk_idx, line_idx)?;
            let kind = match raw.origin_value() {
                DiffLineType::Addition => LineKind::Added,
                DiffLineType::Deletion => LineKind::Removed,
                DiffLineType::Context => LineKind::Context,
                _ => LineKind::Meta,
            };
            match kind {
                LineKind::Added => file.additions += 1,
                LineKind::Removed => file.deletions += 1,
                _ => {}
            }
            hunk.lines.push(DiffLine {
                kind,
                old_no: raw.old_lineno(),
                new_no: raw.new_lineno(),
                content: display_text(raw.content()),
            });
        }
        file.hunks.push(hunk);
    }
    Ok(file)
}

pub fn change_kind_of(delta: Delta) -> ChangeKind {
    match delta {
        Delta::Added | Delta::Copied => ChangeKind::Added,
        Delta::Deleted => ChangeKind::Deleted,
        Delta::Renamed => ChangeKind::Renamed,
        Delta::Typechange => ChangeKind::TypeChanged,
        Delta::Untracked => ChangeKind::Untracked,
        Delta::Conflicted => ChangeKind::Conflicted,
        _ => ChangeKind::Modified,
    }
}

fn path_string(path: Option<&std::path::Path>) -> String {
    path.map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default()
}

/// Turns raw line bytes into printable text: lossy UTF-8, no trailing newline,
/// tabs expanded so columns line up in a monospace font.
fn display_text(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_end_matches(['\n', '\r']);
    text.replace('\t', "    ")
}
