//! Parses a conflicted file's `<<<<<<<` / `=======` / `>>>>>>>` markers into
//! segments, and builds the resolved text from a choice per conflict.

/// One conflict region: the current branch's lines (A) and the incoming ones (B).
#[derive(Debug, Clone)]
pub struct ConflictBlock {
    pub ours: Vec<String>,
    /// Common-ancestor lines, present with `merge.conflictStyle = diff3`.
    pub base: Vec<String>,
    pub theirs: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum Segment {
    Common(Vec<String>),
    Conflict(ConflictBlock),
}

/// What to keep from a conflict region in the output.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Choice {
    pub ours: bool,
    pub theirs: bool,
}

impl Choice {
    pub fn is_resolved(self) -> bool {
        self.ours || self.theirs
    }
}

#[derive(Debug, Clone)]
pub struct ConflictFile {
    pub segments: Vec<Segment>,
    /// Label after `<<<<<<<`, e.g. `HEAD`.
    pub ours_label: String,
    /// Label after `>>>>>>>`, e.g. the merged branch name.
    pub theirs_label: String,
    /// Whether the file ended with a newline.
    trailing_newline: bool,
}

impl ConflictFile {
    /// Parses conflict markers. Returns `None` when the text has no complete conflict.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parser = Parser::default();
        for line in text.lines() {
            parser.feed(line);
        }
        parser.finish(text.ends_with('\n'))
    }

    pub fn conflict_count(&self) -> usize {
        self.segments.iter().filter(|s| matches!(s, Segment::Conflict(_))).count()
    }

    /// The file's text with each conflict replaced according to `choices`
    /// (one per conflict, in order). Unresolved conflicts keep their markers.
    pub fn compose(&self, choices: &[Choice]) -> String {
        let mut lines: Vec<&str> = Vec::new();
        let mut conflict_index = 0;
        let ours_marker = format!("<<<<<<< {}", self.ours_label);
        let theirs_marker = format!(">>>>>>> {}", self.theirs_label);
        for segment in &self.segments {
            match segment {
                Segment::Common(common) => lines.extend(common.iter().map(String::as_str)),
                Segment::Conflict(block) => {
                    let choice = choices.get(conflict_index).copied().unwrap_or_default();
                    conflict_index += 1;
                    if choice.is_resolved() {
                        if choice.ours {
                            lines.extend(block.ours.iter().map(String::as_str));
                        }
                        if choice.theirs {
                            lines.extend(block.theirs.iter().map(String::as_str));
                        }
                    } else {
                        lines.push(&ours_marker);
                        lines.extend(block.ours.iter().map(String::as_str));
                        lines.push("=======");
                        lines.extend(block.theirs.iter().map(String::as_str));
                        lines.push(&theirs_marker);
                    }
                }
            }
        }
        let mut text = lines.join("\n");
        if self.trailing_newline && !text.is_empty() {
            text.push('\n');
        }
        text
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Region {
    #[default]
    Common,
    Ours,
    Base,
    Theirs,
}

#[derive(Default)]
struct Parser {
    segments: Vec<Segment>,
    common: Vec<String>,
    block: Option<ConflictBlock>,
    region: Region,
    ours_label: Option<String>,
    theirs_label: Option<String>,
}

impl Parser {
    fn feed(&mut self, line: &str) {
        match (self.region, marker(line)) {
            (Region::Common, Some(('<', label))) => {
                self.ours_label.get_or_insert_with(|| label.to_owned());
                self.flush_common();
                self.block = Some(ConflictBlock { ours: Vec::new(), base: Vec::new(), theirs: Vec::new() });
                self.region = Region::Ours;
            }
            (Region::Ours, Some(('|', _))) => self.region = Region::Base,
            (Region::Ours | Region::Base, Some(('=', _))) => self.region = Region::Theirs,
            (Region::Theirs, Some(('>', label))) => {
                self.theirs_label.get_or_insert_with(|| label.to_owned());
                if let Some(block) = self.block.take() {
                    self.segments.push(Segment::Conflict(block));
                }
                self.region = Region::Common;
            }
            (region, _) => self.push_line(region, line),
        }
    }

    fn push_line(&mut self, region: Region, line: &str) {
        let line = line.to_owned();
        match (region, self.block.as_mut()) {
            (Region::Ours, Some(block)) => block.ours.push(line),
            (Region::Base, Some(block)) => block.base.push(line),
            (Region::Theirs, Some(block)) => block.theirs.push(line),
            _ => self.common.push(line),
        }
    }

    fn flush_common(&mut self) {
        if !self.common.is_empty() {
            self.segments.push(Segment::Common(std::mem::take(&mut self.common)));
        }
    }

    fn finish(mut self, trailing_newline: bool) -> Option<ConflictFile> {
        if self.region != Region::Common {
            return None;
        }
        self.flush_common();
        let file = ConflictFile {
            segments: self.segments,
            ours_label: self.ours_label.unwrap_or_else(|| "HEAD".to_owned()),
            theirs_label: self.theirs_label.unwrap_or_default(),
            trailing_newline,
        };
        (file.conflict_count() > 0).then_some(file)
    }
}

/// Recognises a 7-character conflict marker; returns its kind and label.
fn marker(line: &str) -> Option<(char, &str)> {
    for kind in ['<', '|', '=', '>'] {
        let prefix = kind.to_string().repeat(7);
        if let Some(rest) = line.strip_prefix(&prefix) {
            let is_marker = if kind == '=' { rest.trim().is_empty() } else { rest.is_empty() || rest.starts_with(' ') };
            if is_marker {
                return Some((kind, rest.trim()));
            }
        }
    }
    None
}
