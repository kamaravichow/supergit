# SuperGit

A fast desktop Git client written in Rust, built with [egui](https://github.com/emilk/egui) and [git2](https://github.com/rust-lang/git2-rs).

## Features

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

**Branches, remotes, tags, stashes**
- Create, rename, delete and check out branches; ahead/behind counts against the upstream
- Check out remote branches as tracking branches; delete remote branches
- Merge and rebase, with a banner to continue or abort and Ours/Theirs conflict resolution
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
| ⌘/Ctrl + 1 / 2 | Changes / History view |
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
  state.rs         open repository plus cached status, branches and history
  jobs.rs          background runner for git CLI commands
  settings.rs      persisted preferences and recent repositories
  platform.rs      file manager, terminal and default-app hand-offs
  git/
    repo.rs        local operations via git2 (status, staging, commits, refs, stash, blame)
    diff.rs        diff model: files, hunks, lines, side-by-side pairing
    graph.rs       commit graph lane layout
    cli.rs         operations run through the git executable
    models.rs      plain data types shared with the UI
  ui/
    toolbar.rs     menu bar, toolbar, operation banner, status bar
    sidebar.rs     branches, remotes, tags, stashes
    changes.rs     working tree lists and commit box
    history.rs     graph, commit list and commit details
    diff_view.rs   diff renderer
    dialogs.rs     modal forms
    blame.rs       blame window
    welcome.rs     start screen
    theme.rs       colours and date formatting
```

UI code never changes the repository directly. Views push `Action`s, and `SuperGitApp::apply` performs them after the frame is drawn, then refreshes the cached state.
