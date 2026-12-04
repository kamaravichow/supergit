//! A map of the repository: tracked files grouped by folder, and the
//! dependencies between them found by reading their import statements.

mod imports;
mod paths;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::Result;
use git2::Repository;

/// Above this many tracked files, the map shows only the first ones.
const MAX_FILES: usize = 2500;
/// Files larger than this are listed but not read for imports.
const MAX_PARSE_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileCategory {
    Code,
    Test,
    Docs,
    Config,
    Asset,
    Other,
}

impl FileCategory {
    pub const ALL: [FileCategory; 6] = [
        FileCategory::Code,
        FileCategory::Test,
        FileCategory::Docs,
        FileCategory::Config,
        FileCategory::Asset,
        FileCategory::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FileCategory::Code => "Code",
            FileCategory::Test => "Tests",
            FileCategory::Docs => "Docs",
            FileCategory::Config => "Config",
            FileCategory::Asset => "Assets",
            FileCategory::Other => "Other",
        }
    }

    fn of(path: &str) -> Self {
        let lower = path.to_lowercase();
        let name = lower.rsplit('/').next().unwrap_or(&lower);
        let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
        let in_test_dir = lower.split('/').any(|part| matches!(part, "test" | "tests" | "__tests__" | "spec"));
        let is_test_name = name.contains(".test.") || name.contains(".spec.") || name.starts_with("test_") || name.ends_with("_test.rs") || name.ends_with("_test.go");
        if is_test_name || (in_test_dir && is_code_ext(ext)) {
            return FileCategory::Test;
        }
        match ext {
            e if is_code_ext(e) => FileCategory::Code,
            "md" | "mdx" | "rst" | "txt" | "adoc" => FileCategory::Docs,
            "json" | "toml" | "yaml" | "yml" | "ini" | "cfg" | "lock" | "xml" | "plist" | "env" | "editorconfig" => FileCategory::Config,
            "png" | "jpg" | "jpeg" | "gif" | "svg" | "ico" | "icns" | "webp" | "ttf" | "otf" | "woff" | "woff2" | "mp3" | "wav" | "mp4" => FileCategory::Asset,
            _ if name.starts_with('.') => FileCategory::Config,
            _ => FileCategory::Other,
        }
    }
}

fn is_code_ext(ext: &str) -> bool {
    matches!(
        ext,
        "rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "vue" | "svelte" | "py" | "go" | "java" | "kt"
            | "swift" | "c" | "h" | "cc" | "cpp" | "hpp" | "cs" | "rb" | "php" | "scala" | "dart" | "css" | "scss" | "html"
    )
}

#[derive(Debug, Clone)]
pub struct MapFile {
    pub path: String,
    /// Folder of the file, `""` for the repository root.
    pub dir: String,
    pub name: String,
    pub category: FileCategory,
    pub lines: usize,
}

#[derive(Debug, Clone, Default)]
pub struct CodeMap {
    pub files: Vec<MapFile>,
    /// `(from, to)`: file `from` imports file `to` (indices into `files`).
    pub edges: Vec<(usize, usize)>,
    /// Tracked files left out because the repository is larger than the map's limit.
    pub omitted: usize,
}

impl CodeMap {
    /// Reads the tracked files of the repository at `git_dir`.
    pub fn scan(git_dir: &Path) -> Result<Self> {
        let repo = Repository::open(git_dir)?;
        let workdir = repo.workdir().map(Path::to_path_buf).unwrap_or_default();
        let index = repo.index()?;
        let mut paths: Vec<String> = index.iter().map(|e| String::from_utf8_lossy(&e.path).into_owned()).collect();
        paths.sort();
        paths.dedup();
        let omitted = paths.len().saturating_sub(MAX_FILES);
        paths.truncate(MAX_FILES);

        let known: HashSet<String> = paths.iter().cloned().collect();
        let position: HashMap<&str, usize> = paths.iter().enumerate().map(|(i, p)| (p.as_str(), i)).collect();
        let mut files = Vec::with_capacity(paths.len());
        let mut edges = Vec::new();
        for (from, path) in paths.iter().enumerate() {
            let text = read_text(&workdir.join(path));
            let lines = text.as_deref().map_or(0, |t| t.lines().count());
            if let Some(text) = &text {
                for target in imports::resolve(path, text, &known) {
                    if let Some(&to) = position.get(target.as_str())
                        && to != from
                    {
                        edges.push((from, to));
                    }
                }
            }
            let (dir, name) = paths::split(path);
            files.push(MapFile {
                path: path.clone(),
                dir: dir.to_owned(),
                name: name.to_owned(),
                category: FileCategory::of(path),
                lines,
            });
        }
        edges.sort_unstable();
        edges.dedup();
        Ok(Self { files, edges, omitted })
    }
}

fn read_text(path: &Path) -> Option<String> {
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_PARSE_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    if bytes.iter().take(8000).any(|&b| b == 0) {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}
