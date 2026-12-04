# SuperGit

A fast desktop Git client written in Rust, built with [egui](https://github.com/emilk/egui) and [git2](https://github.com/rust-lang/git2-rs).

## Features

**Navigation**
- Icon rail for the four views (Changes, Commit Graph, Review, Code Map) with change/conflict badges
- Command palette (⌘/Ctrl + K): fuzzy search across views, git commands, branches, tags, conflicts and recent repositories
- Toolbar with Fetch, Pull, Push, Branch, Stash, Pop and Terminal

**Repositories**
- Open any folder (or a subfolder of a repository); offers to `git init` plain folders
- Create new repositories, clone from a URL
- Recent repositories list; reopens the last one on launch
- `supergit <path>` opens a folder from the terminal
- Reveal in Finder/Explorer, open a terminal, open files in their default app

**Working tree**
- Unstaged, staged and conflicted file lists with status badges
- Stage and unstage per file, all at once, or **per hunk**
- Discard changes per file, per hunk, or everything (with confirmation)
- Add untracked files or extensions to `.gitignore`
- Commit with summary and description, amend the last commit, ⌘/Ctrl+Enter to commit

**Diffs**
- Unified and side-by-side layouts
- Line numbers, add/remove highlighting, binary and rename detection
- Only visible rows are drawn, so large diffs stay fast

**History**
- Commit graph with lanes, branch and tag labels
- Current branch or all branches; search by message, author or SHA
- Commit details: author, date, parents, full message, changed files and diffs
- Check out a commit, create a branch or tag on it, cherry-pick, revert, reset (soft/mixed/hard)
- Blame for any tracked file

**Review**
- Compare any two branches like a pull request: files changed since the merge base and the commits involved
- Changed files as a folder tree with +/− counts; mark files as viewed and track progress

**Code map**
- Every tracked file grouped by folder, with arrows for imports (Rust, JS/TS, Python, C/C++)
- Pan and zoom, fold folders, filter by category, search
- Select a file to see what it imports, what imports it, and when it last changed

**Branches, remotes, tags, stashes**
- Create, rename, delete and check out branches; ahead/behind counts against the upstream
- Check out remote branches as tracking branches; delete remote branches
- Merge and rebase, with a banner to continue or abort and Ours/Theirs conflict resolution
- **Conflict prediction**: the current branch is merged in memory with its upstream and the default branch in the background; a warning in the toolbar lists the files that would conflict and offers rebase, merge or review
- **Merge tool**: conflicted files open in an A (current) / B (incoming) view with a checkbox per conflict, a live Output pane, conflict navigation and hand editing; saving writes and stages the file
- Fetch (all remotes, prune), pull (merge or rebase), push, publish new branches, force push with lease
- Add and remove remotes
- Lightweight and annotated tags, push tags
- Stash (optionally with untracked files), apply, pop, drop, view a stash's contents

## Requirements

- Rust 1.88 or newer (edition 2024)
- `git` on your `PATH`: clone, fetch, pull, push, merge, rebase, cherry-pick and revert run through it, so your SSH keys, credential helpers, hooks and config work exactly as they do in a terminal.

## Build and run

```sh
cargo run --release              # welcome screen or last repository
cargo run --release -- ~/code/x  # open a specific folder
```

The binary is at `target/release/supergit`.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| ⌘/Ctrl + O | Open repository |
| F5 or ⌘/Ctrl + R | Refresh |
| ⌘/Ctrl + K | Command palette |
| ⌘/Ctrl + 1 / 2 / 3 / 4 | Changes / Commit Graph / Review / Code Map |
| n / p, 1 / 2, ⌘/Ctrl + S | Merge tool: next/previous conflict, take A/B, save |
| v | Review: mark file viewed and jump to the next one |
| ⌘/Ctrl + Enter | Commit |
| Double-click a file | Stage / unstage it |
| Double-click a branch | Check it out |

The app also refreshes automatically when its window regains focus.

## Code layout

```
src/
  main.rs          window setup and startup path
  app.rs           layout, shortcuts, background jobs; applies every Action
  actions.rs       Action enum: everything the UI can request
  background.rs    one-off results computed on a worker thread
  state/           open repository plus cached status, branches and history;
                   merge tool session, review and code map state
  jobs.rs          background runner for git CLI commands
  settings.rs      persisted preferences and recent repositories
  platform.rs      file manager, terminal and default-app hand-offs
  git/
    repo.rs        local operations via git2 (status, staging, commits, refs, stash, blame)
    diff.rs        diff model: files, hunks, lines, side-by-side pairing
    graph.rs       commit graph lane layout
    cli.rs         operations run through the git executable
    models.rs      plain data types shared with the UI
    conflicts.rs   conflict marker parsing and resolution output
    conflict_check.rs  in-memory merge to predict conflicts
    stats.rs       per-commit change sizes, computed in the background
  codemap/         tracked files, categories and import resolution
  ui/
    toolbar.rs     menu bar, toolbar, operation banner, status bar
    sidebar.rs     branches, remotes, tags, stashes
    changes.rs     working tree lists and commit box
    history.rs     commit graph view and commit details
    commit_graph.rs / activity_minimap.rs  graph table and activity strip
    merge_tool.rs  A / B / Output conflict resolver
    review.rs      branch comparison
    code_map/      map layout and canvas
    file_tree.rs   collapsible changed-files tree
    nav_rail.rs, command_palette.rs, conflict_alert.rs  navigation
    diff_view.rs   diff renderer
    dialogs.rs     modal forms
    blame.rs       blame window
    welcome.rs     start screen
    theme.rs       colours and date formatting
```

UI code never changes the repository directly. Views push `Action`s, and `SuperGitApp::apply` performs them after the frame is drawn, then refreshes the cached state.
