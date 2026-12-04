//! Finds which repository files a source file depends on. Only imports that
//! point into the repository are kept; packages and the standard library are
//! ignored. The parsing is deliberately lightweight (line based), which is
//! enough to draw a map, not to compile anything.

use std::collections::HashSet;

use super::paths;

const JS_EXTENSIONS: [&str; 8] = ["ts", "tsx", "js", "jsx", "mjs", "cjs", "vue", "svelte"];

/// Repository paths of the files that `path` imports.
pub fn resolve(path: &str, text: &str, known: &HashSet<String>) -> Vec<String> {
    let ext = path.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    let mut found = match ext {
        "rs" => rust_imports(path, text, known),
        "py" => python_imports(path, text, known),
        "c" | "h" | "cc" | "cpp" | "hpp" => c_includes(path, text, known),
        e if JS_EXTENSIONS.contains(&e) => js_imports(path, text, known),
        _ => Vec::new(),
    };
    found.sort();
    found.dedup();
    found
}

fn first_known(candidates: impl IntoIterator<Item = String>, known: &HashSet<String>) -> Option<String> {
    candidates.into_iter().find(|c| known.contains(c))
}

// ----------------------------------------------------------------------------
// Rust: `mod x;` and `use crate::/super::/self::` paths.

fn rust_imports(path: &str, text: &str, known: &HashSet<String>) -> Vec<String> {
    let module = RustModule::of(path, known);
    let mut found = Vec::new();
    for statement in rust_statements(text) {
        if let Some(name) = statement.strip_prefix("mod ") {
            let name = name.trim();
            let dir = &module.own_dir;
            found.extend(first_known([format!("{dir}/{name}.rs"), format!("{dir}/{name}/mod.rs")].map(trim_slash), known));
        } else if let Some(tree) = statement.strip_prefix("use ") {
            for use_path in expand_use_tree(tree) {
                found.extend(module.resolve_use(&use_path, known));
            }
        }
    }
    found
}

/// `use` and `mod` statements with visibility removed, joined across lines.
fn rust_statements(text: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(open) = current.as_mut() {
            open.push(' ');
            open.push_str(line);
        } else {
            let stripped = strip_visibility(line);
            let is_mod_decl = stripped.starts_with("mod ") && !stripped.contains('{');
            if stripped.starts_with("use ") || is_mod_decl {
                current = Some(stripped.to_owned());
            }
        }
        if let Some(open) = current.take_if(|s| s.contains(';')) {
            let body = open.split(';').next().unwrap_or_default().to_owned();
            statements.push(body);
        }
    }
    statements
}

fn strip_visibility(line: &str) -> &str {
    let Some(rest) = line.strip_prefix("pub") else { return line };
    let rest = rest.trim_start();
    match rest.strip_prefix('(') {
        Some(inner) => inner.split_once(')').map_or(rest, |(_, after)| after.trim_start()),
        None => rest,
    }
}

/// Expands `a::{b, c::{d, e}}` into `a::b`, `a::c::d`, `a::c::e`.
fn expand_use_tree(tree: &str) -> Vec<String> {
    // Keep `x as y` recognisable after whitespace is removed.
    let tree: String = tree.replace(" as ", "~").chars().filter(|c| !c.is_whitespace()).collect();
    let mut out = Vec::new();
    expand_into("", &tree, &mut out);
    out
}

fn expand_into(prefix: &str, tree: &str, out: &mut Vec<String>) {
    let Some(open) = tree.find('{') else {
        let path = tree.split('~').next().unwrap_or(tree).trim_end_matches("::*");
        out.push(format!("{prefix}{path}"));
        return;
    };
    let head = &tree[..open];
    let inner = tree[open + 1..].strip_suffix('}').unwrap_or(&tree[open + 1..]);
    for item in split_top_level(inner) {
        let item = if item == "self" { head.trim_end_matches("::") } else { item };
        let next_prefix = if item == head.trim_end_matches("::") { prefix.to_owned() } else { format!("{prefix}{head}") };
        expand_into(&next_prefix, item, out);
    }
}

/// Splits on commas that are not inside braces.
fn split_top_level(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    for (i, c) in text.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts.into_iter().filter(|p| !p.is_empty()).collect()
}

/// Where a Rust source file sits in its crate's module tree.
struct RustModule {
    /// Folder holding the crate root (`main.rs` / `lib.rs`).
    crate_dir: String,
    /// Folder for this module's child modules.
    own_dir: String,
    /// Folder for the parent module's children (`super::`).
    parent_dir: String,
}

impl RustModule {
    fn of(path: &str, known: &HashSet<String>) -> Self {
        let (dir, name) = paths::split(path);
        let is_dir_module = matches!(name, "mod.rs" | "lib.rs" | "main.rs");
        let own_dir = if is_dir_module { dir.to_owned() } else { trim_slash(format!("{dir}/{}", paths::stem(name))) };
        let parent_dir = if is_dir_module { paths::parent(dir).to_owned() } else { dir.to_owned() };
        Self { crate_dir: crate_root_dir(dir, known), own_dir, parent_dir }
    }

    fn resolve_use(&self, use_path: &str, known: &HashSet<String>) -> Option<String> {
        let mut segments: Vec<&str> = use_path.split("::").filter(|s| !s.is_empty()).collect();
        let base = match segments.first().copied() {
            Some("crate") => &self.crate_dir,
            Some("super") => &self.parent_dir,
            Some("self") => &self.own_dir,
            _ => return None,
        };
        segments.remove(0);
        // The longest prefix of the path that names a module file wins.
        (1..=segments.len()).rev().find_map(|len| {
            let module = segments[..len].join("/");
            let joined = trim_slash(format!("{base}/{module}"));
            first_known([format!("{joined}.rs"), format!("{joined}/mod.rs")], known)
        })
    }
}

/// The nearest folder at or above `dir` with a `main.rs` or `lib.rs`.
fn crate_root_dir(dir: &str, known: &HashSet<String>) -> String {
    let mut current = dir;
    loop {
        let has_root = ["main.rs", "lib.rs"].iter().any(|root| known.contains(&trim_slash(format!("{current}/{root}"))));
        if has_root || current.is_empty() {
            return current.to_owned();
        }
        current = paths::parent(current);
    }
}

fn trim_slash(path: String) -> String {
    path.trim_start_matches('/').to_owned()
}

// ----------------------------------------------------------------------------
// JavaScript / TypeScript: relative `import … from './x'`, `require('./x')`.

fn js_imports(path: &str, text: &str, known: &HashSet<String>) -> Vec<String> {
    let (dir, _) = paths::split(path);
    let mut found = Vec::new();
    for line in text.lines() {
        for spec in js_specifiers(line) {
            if spec.starts_with('.') {
                found.extend(resolve_js(&paths::join(dir, spec), known));
            }
        }
    }
    found
}

/// Quoted module specifiers that follow `from`, `import` or `require(`.
fn js_specifiers(line: &str) -> Vec<&str> {
    let mut specs = Vec::new();
    for keyword in ["from ", "import ", "import(", "require("] {
        let mut rest = line;
        while let Some(pos) = rest.find(keyword) {
            let after = rest[pos + keyword.len()..].trim_start();
            if let Some(spec) = quoted(after) {
                specs.push(spec);
            }
            rest = &rest[pos + keyword.len()..];
        }
    }
    specs
}

fn quoted(text: &str) -> Option<&str> {
    let quote = text.chars().next().filter(|c| matches!(c, '\'' | '"' | '`'))?;
    let inner = &text[1..];
    inner.find(quote).map(|end| &inner[..end])
}

fn resolve_js(base: &str, known: &HashSet<String>) -> Option<String> {
    let mut candidates = vec![base.to_owned()];
    candidates.extend(JS_EXTENSIONS.iter().map(|ext| format!("{base}.{ext}")));
    candidates.extend(JS_EXTENSIONS.iter().map(|ext| format!("{base}/index.{ext}")));
    first_known(candidates, known)
}

// ----------------------------------------------------------------------------
// Python: `import a.b` and `from .a import b`.

fn python_imports(path: &str, text: &str, known: &HashSet<String>) -> Vec<String> {
    let (dir, _) = paths::split(path);
    let mut found = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("from ") {
            let mut parts = rest.split_whitespace();
            let module = parts.next().unwrap_or_default();
            let names = rest.split_once(" import ").map(|(_, n)| n).unwrap_or_default();
            let base = python_module_dir(dir, module);
            found.extend(resolve_python(&base, known));
            // `from pkg import submodule` may name modules too.
            for name in names.split(',').map(|n| n.split_whitespace().next().unwrap_or_default()) {
                if !name.is_empty() && name != "*" && name != "(" {
                    found.extend(resolve_python(&trim_slash(format!("{base}/{name}")), known));
                }
            }
        } else if let Some(rest) = line.strip_prefix("import ") {
            for module in rest.split(',').map(|m| m.split_whitespace().next().unwrap_or_default()) {
                found.extend(resolve_python(&python_module_dir(dir, module), known));
            }
        }
    }
    found
}

/// Turns `..pkg.mod` (relative to `dir`) or `pkg.mod` into a path without extension.
fn python_module_dir(dir: &str, module: &str) -> String {
    let dots = module.chars().take_while(|&c| c == '.').count();
    let dotted = module[dots..].replace('.', "/");
    if dots == 0 {
        return dotted;
    }
    let mut base = dir;
    for _ in 1..dots {
        base = paths::parent(base);
    }
    trim_slash(format!("{base}/{dotted}")).trim_end_matches('/').to_owned()
}

fn resolve_python(module: &str, known: &HashSet<String>) -> Option<String> {
    if module.is_empty() {
        return None;
    }
    let roots = ["", "src/"];
    first_known(
        roots.iter().flat_map(|root| [format!("{root}{module}.py"), format!("{root}{module}/__init__.py")]),
        known,
    )
}

// ----------------------------------------------------------------------------
// C / C++: `#include "x.h"`.

fn c_includes(path: &str, text: &str, known: &HashSet<String>) -> Vec<String> {
    let (dir, _) = paths::split(path);
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("#include"))
        .filter_map(|rest| quoted(rest.trim_start()))
        .filter_map(|header| first_known([paths::join(dir, header), header.to_owned(), format!("include/{header}")], known))
        .collect()
}
