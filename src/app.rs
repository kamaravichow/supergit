//! Top-level application: lays out the window, collects actions from the
//! views and applies them to the repository.

use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use chrono::Local;
use egui::{Key, Modifiers, RichText, ScrollArea, Ui};

use crate::actions::{Action, View};
use crate::git::cli::{self, GitCommand};
use crate::git::{ChangeKind, RepoOperation, short_oid};
use crate::jobs::{JobResult, JobRunner, OnSuccess};
use crate::platform;
use crate::settings::{DiffMode, Settings};
use crate::state::{BlameView, ChangeSelection, RepoState};
use crate::ui::dialogs::{self, Dialog, DialogOutcome};
use crate::ui::toolbar::{self, StatusMessage};
use crate::ui::command_palette::{self, Palette, PaletteOutcome};
use crate::ui::{blame, changes, code_map, history, nav_rail, review, sidebar, theme, welcome};

const MAX_LOG_ENTRIES: usize = 500;

struct LogEntry {
    time: String,
    text: String,
    is_error: bool,
}

pub struct SuperGitApp {
    settings: Settings,
    repo: Option<RepoState>,
    view: View,
    dialog: Option<Dialog>,
    dialog_just_opened: bool,
    jobs: JobRunner,
    log: Vec<LogEntry>,
    status_message: Option<StatusMessage>,
    applied_dark_mode: bool,
    window_was_focused: bool,
    palette: Option<Palette>,
}

impl SuperGitApp {
    /// Opens `initial_path` if given, otherwise the last repository used.
    pub fn new(cc: &eframe::CreationContext<'_>, initial_path: Option<PathBuf>) -> Self {
        let settings = Settings::load(cc.storage);
        theme::configure_fonts(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx, settings.dark_mode);
        let mut app = Self {
            applied_dark_mode: settings.dark_mode,
            settings,
            repo: None,
            view: View::Changes,
            dialog: None,
            dialog_just_opened: false,
            jobs: JobRunner::new(),
            log: Vec::new(),
            status_message: None,
            window_was_focused: true,
            palette: None,
        };
        let startup_repo = initial_path.or_else(|| app.settings.last_repository.clone());
        if let Some(path) = startup_repo.filter(|p| p.exists()) {
            app.open_repository(&cc.egui_ctx, &path);
        }
        app
    }

    // ------------------------------------------------------------------------
    // Layout

    fn draw(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        egui::Panel::top("menu-bar").show(ui, |ui| {
            toolbar::menu_bar(ui, self.repo.as_ref(), &mut self.settings, actions);
        });

        egui::Panel::bottom("status-bar").show(ui, |ui| {
            toolbar::status_bar(
                ui,
                self.repo.as_ref(),
                self.jobs.running_labels(),
                self.status_message.as_ref(),
                &mut self.settings.show_output_panel,
            );
        });

        if self.settings.show_output_panel {
            egui::Panel::bottom("output-panel")
                .resizable(true)
                .default_size(160.0)
                .show(ui, |ui| self.draw_output(ui));
        }

        let allow_keyboard = self.dialog.is_none()
            && self.palette.is_none()
            && self.repo.as_ref().is_none_or(|s| s.blame.is_none());

        let Some(state) = self.repo.as_mut() else {
            egui::CentralPanel::default().show(ui, |ui| {
                welcome::show(ui, &self.settings.recent_repositories, allow_keyboard, actions);
            });
            return;
        };

        egui::Panel::top("main-toolbar").show(ui, |ui| {
            ui.add_space(4.0);
            toolbar::main_toolbar(ui, state, self.jobs.is_busy(), actions);
            ui.add_space(2.0);
            toolbar::operation_banner(ui, state, actions);
        });

        egui::Panel::left("nav-rail")
            .resizable(false)
            .exact_size(nav_rail::WIDTH)
            .show(ui, |ui| nav_rail::show(ui, state, self.view, actions));

        // Review and Code Map bring their own side panels; give them the room.
        if matches!(self.view, View::Changes | View::History) {
            egui::Panel::left("sidebar")
                .resizable(true)
                .default_size(240.0)
                .size_range(180.0..=420.0)
                .show(ui, |ui| sidebar::show(ui, state, actions));
        }

        egui::CentralPanel::default().show(ui, |ui| match self.view {
            View::Changes => changes::show(ui, state, self.settings.diff_mode, allow_keyboard, actions),
            View::History => history::show(
                ui,
                state,
                self.settings.diff_mode,
                &mut self.settings.history_all_branches,
                allow_keyboard,
                actions,
            ),
            View::Review => review::show(ui, state, self.settings.diff_mode, allow_keyboard, actions),
            View::Map => code_map::show(ui, state, actions),
        });
    }

    fn draw_output(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Git output").strong());
            if ui.small_button("Clear").clicked() {
                self.log.clear();
            }
        });
        ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            for entry in &self.log {
                let color = if entry.is_error { ui.visuals().error_fg_color } else { ui.visuals().text_color() };
                ui.horizontal_top(|ui| {
                    ui.weak(RichText::new(&entry.time).monospace());
                    ui.add(egui::Label::new(RichText::new(&entry.text).monospace().color(color)).selectable(true));
                });
            }
        });
    }

    fn open_dialog(&mut self, dialog: Dialog) {
        self.dialog = Some(dialog);
        self.dialog_just_opened = true;
    }

    fn draw_overlays(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if let Some(dialog) = self.dialog.as_mut() {
            match dialogs::show(ctx, dialog, &mut self.dialog_just_opened) {
                DialogOutcome::Open => {}
                DialogOutcome::Closed => self.dialog = None,
                DialogOutcome::Submitted(action) => {
                    self.dialog = None;
                    actions.push(action);
                }
            }
        }
        if let Some(palette) = self.palette.as_mut() {
            let commands = command_palette::commands(self.repo.as_ref(), &self.settings.recent_repositories);
            match command_palette::show(ctx, palette, &commands) {
                PaletteOutcome::Open => {}
                PaletteOutcome::Closed => self.palette = None,
                PaletteOutcome::Run(run) => {
                    self.palette = None;
                    actions.extend(run);
                }
            }
        }
        if let Some(state) = self.repo.as_mut()
            && let Some(view) = &state.blame
            && !blame::show(ctx, view, actions)
        {
            state.blame = None;
        }
    }

    fn collect_shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if self.dialog.is_some() || self.palette.is_some() {
            return;
        }
        let typing = ctx.egui_wants_keyboard_input();
        let has_repo = self.repo.is_some();
        let busy = self.jobs.is_busy();
        let has_remote = self.repo.as_ref().is_some_and(|s| !s.remotes.is_empty());
        let has_branch = self.repo.as_ref().is_some_and(|s| s.head.branch.is_some());
        let has_changes = self.repo.as_ref().is_some_and(|s| !s.status.is_clean());
        let head_label = self.repo.as_ref().map(|s| s.head.label());

        let mut focus_history_search = false;
        let mut toggle_diff_mode = false;
        let mut toggle_output = false;

        ctx.input_mut(|input| {
            let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;

            if input.consume_key(Modifiers::COMMAND, Key::O) {
                actions.push(Action::PickRepositoryFolder);
            }
            if input.consume_key(Modifiers::COMMAND, Key::R)
                || (!typing && input.consume_key(Modifiers::NONE, Key::F5))
            {
                actions.push(Action::Refresh);
            }
            if input.consume_key(Modifiers::COMMAND, Key::K) {
                actions.push(Action::OpenCommandPalette);
            }
            let view_keys = [Key::Num1, Key::Num2, Key::Num3, Key::Num4];
            for (view, key) in View::ALL.into_iter().zip(view_keys) {
                if has_repo && input.consume_key(Modifiers::COMMAND, key) {
                    actions.push(Action::SetView(view));
                }
            }
            if input.consume_key(Modifiers::COMMAND, Key::D) {
                toggle_diff_mode = true;
            }
            if input.consume_key(Modifiers::COMMAND, Key::J) {
                toggle_output = true;
            }
            if has_repo && input.consume_key(Modifiers::COMMAND, Key::F) {
                actions.push(Action::SetView(View::History));
                focus_history_search = true;
            }
            if has_repo && input.consume_key(Modifiers::COMMAND, Key::N) {
                actions.push(Action::ShowDialog(Dialog::CreateBranch {
                    name: String::new(),
                    start: None,
                    start_label: head_label.unwrap_or_default(),
                    checkout: true,
                }));
            }
            if has_repo && has_remote && !busy && input.consume_key(cmd_shift, Key::F) {
                actions.push(Action::Fetch);
            }
            if has_repo && has_remote && !busy && input.consume_key(cmd_shift, Key::L) {
                actions.push(Action::Pull);
            }
            if has_repo && has_remote && has_branch && !busy && input.consume_key(cmd_shift, Key::P) {
                actions.push(Action::Push { force: false });
            }
            if has_repo && has_changes && input.consume_key(cmd_shift, Key::S) {
                actions.push(Action::ShowDialog(Dialog::Stash {
                    message: String::new(),
                    include_untracked: true,
                }));
            }
            if !typing
                && (input.consume_key(Modifiers::NONE, Key::Questionmark)
                    || input.consume_key(Modifiers::SHIFT, Key::Slash))
            {
                actions.push(Action::ShowDialog(Dialog::Shortcuts));
            }
        });

        if toggle_diff_mode {
            self.settings.diff_mode = match self.settings.diff_mode {
                DiffMode::Unified => DiffMode::SideBySide,
                DiffMode::SideBySide => DiffMode::Unified,
            };
        }
        if toggle_output {
            self.settings.show_output_panel = !self.settings.show_output_panel;
        }
        if focus_history_search {
            ctx.memory_mut(|m| m.request_focus(history::search_input_id()));
        }
    }

    // ------------------------------------------------------------------------
    // Messages and logging

    fn log(&mut self, text: impl Into<String>, is_error: bool) {
        self.log.push(LogEntry { time: Local::now().format("%H:%M:%S").to_string(), text: text.into(), is_error });
        if self.log.len() > MAX_LOG_ENTRIES {
            self.log.drain(..self.log.len() - MAX_LOG_ENTRIES);
        }
    }

    fn notify(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.log(text.clone(), false);
        self.status_message = Some(StatusMessage { text, is_error: false });
    }

    fn report_error(&mut self, context: &str, error: impl std::fmt::Display) {
        let text = format!("{context}: {error}");
        self.log(text.clone(), true);
        self.status_message = Some(StatusMessage { text, is_error: true });
    }

    // ------------------------------------------------------------------------
    // Repository lifecycle

    fn open_repository(&mut self, ctx: &egui::Context, path: &Path) {
        match RepoState::open(path, self.settings.history_all_branches) {
            Ok(state) => self.set_repository(ctx, state),
            Err(error) => {
                let is_plain_folder = path.is_dir() && error.to_string().contains("not inside a Git repository");
                if is_plain_folder {
                    self.open_dialog(Dialog::confirm(
                        "Not a Git repository",
                        format!("{} is not a Git repository. Create a new repository there?", path.display()),
                        "Create repository",
                        Action::InitRepository(path.to_path_buf()),
                    ));
                } else {
                    self.report_error("Could not open repository", error);
                }
            }
        }
    }

    fn init_repository(&mut self, ctx: &egui::Context, path: &Path) {
        match RepoState::init(path, self.settings.history_all_branches) {
            Ok(state) => {
                self.set_repository(ctx, state);
                self.notify(format!("Created a new repository in {}", path.display()));
            }
            Err(error) => self.report_error("Could not create repository", error),
        }
    }

    fn set_repository(&mut self, ctx: &egui::Context, state: RepoState) {
        let workdir = state.repo.workdir().to_path_buf();
        self.settings.remember_repository(&workdir);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{} — SuperGit", state.repo.name())));
        self.log(format!("Opened {}", workdir.display()), false);
        self.repo = Some(state);
        self.view = View::Changes;
        if let Some(state) = self.repo.as_mut() {
            state.request_conflict_check(self.settings.detect_conflicts);
        }
        self.status_message = None;
    }

    fn close_repository(&mut self, ctx: &egui::Context) {
        self.repo = None;
        self.settings.last_repository = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Title("SuperGit".to_owned()));
    }

    fn refresh(&mut self) {
        let all_refs = self.settings.history_all_branches;
        let Some(state) = self.repo.as_mut() else { return };
        let result = state.refresh(all_refs);
        state.request_conflict_check(self.settings.detect_conflicts);
        if let Err(error) = result {
            self.report_error("Refresh failed", error);
        }
    }

    // ------------------------------------------------------------------------
    // Running operations

    /// Runs a quick local operation, then refreshes. Errors go to the status bar.
    fn run_local(&mut self, description: &str, op: impl FnOnce(&mut RepoState) -> Result<()>) {
        let Some(state) = self.repo.as_mut() else { return };
        match op(state) {
            Ok(()) => {
                self.log(description, false);
                self.refresh();
            }
            Err(error) => {
                self.report_error(description, error);
                self.refresh();
            }
        }
    }

    /// Starts a `git` CLI command in the background.
    fn run_git(&mut self, ctx: &egui::Context, label: &str, command: GitCommand) {
        self.log(format!("$ {}", command.display()), false);
        self.jobs.spawn(ctx, label, command, OnSuccess::Refresh, None);
    }

    fn repo_path(&self) -> Option<PathBuf> {
        self.repo.as_ref().map(|s| s.repo.workdir().to_path_buf())
    }

    fn finish_job(&mut self, ctx: &egui::Context, job: JobResult) {
        match job.result {
            Ok(output) => {
                if !output.trim().is_empty() {
                    self.log(output.trim_end(), false);
                }
                self.notify(format!("{} finished", job.label));
                match (job.on_success, job.open_path) {
                    (OnSuccess::OpenRepository, Some(path)) => self.open_repository(ctx, &path),
                    _ => self.refresh(),
                }
            }
            Err(error) => {
                self.report_error(&job.label, error.trim());
                // Failed merges and rebases still change the repository state.
                self.refresh();
            }
        }
    }

    fn pick_folder(title: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().set_title(title).pick_folder()
    }

    // ------------------------------------------------------------------------
    // Applying actions

    fn apply(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::PickRepositoryFolder => {
                if let Some(folder) = Self::pick_folder("Open repository") {
                    self.open_repository(ctx, &folder);
                }
            }
            Action::PickFolderToInit => {
                if let Some(folder) = Self::pick_folder("Choose a folder for the new repository") {
                    self.init_repository(ctx, &folder);
                }
            }
            Action::InitRepository(path) => self.init_repository(ctx, &path),
            Action::OpenRepository(path) => self.open_repository(ctx, &path),
            Action::CloseRepository => self.close_repository(ctx),
            Action::ForgetRecent(path) => self.settings.forget_repository(&path),
            Action::Refresh => self.refresh(),
            Action::SetView(view) => self.view = view,
            Action::ShowDialog(dialog) => self.open_dialog(dialog),
            Action::OpenCommandPalette => self.palette = Some(Palette::new()),
            Action::ToggleDarkMode => self.settings.dark_mode = !self.settings.dark_mode,
            Action::SetConflictDetection(enabled) => {
                self.settings.detect_conflicts = enabled;
                if let Some(state) = self.repo.as_mut() {
                    state.request_conflict_check(enabled);
                }
                if !enabled {
                    self.notify("Conflict detection turned off (View menu to turn it back on)");
                }
            }
            Action::CopyText(text) => ctx.copy_text(text),
            Action::Clone { url, destination } => self.start_clone(ctx, &url, destination),
            other => {
                if self.repo.is_some() {
                    self.apply_repo_action(ctx, other);
                }
            }
        }
    }

    fn apply_repo_action(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            // Working tree ------------------------------------------------------
            Action::SelectChange(area, path) => {
                self.with_state(|s| s.select_change(ChangeSelection::Working(area, path)));
            }
            Action::SelectConflict(path) => {
                self.with_state(|s| s.select_change(ChangeSelection::Conflict(path)));
            }
            Action::StageFile(path) => {
                self.with_state(|s| s.advance_selection_past(crate::git::ChangeArea::Unstaged, &path));
                self.run_local(&format!("Stage {path}"), |s| s.repo.stage_path(&path));
            }
            Action::UnstageFile(path) => {
                self.with_state(|s| s.advance_selection_past(crate::git::ChangeArea::Staged, &path));
                self.run_local(&format!("Unstage {path}"), |s| s.repo.unstage_path(&path));
            }
            Action::StageAll => self.run_local("Stage all", |s| s.repo.stage_all()),
            Action::UnstageAll => self.run_local("Unstage all", |s| s.repo.unstage_all()),
            Action::DiscardFile(change) => {
                self.run_local(&format!("Discard {}", change.path), |s| s.repo.discard_path(&change))
            }
            Action::DiscardAll => self.run_local("Discard all changes", |s| {
                for change in s.status.unstaged.clone() {
                    s.repo.discard_path(&change)?;
                }
                Ok(())
            }),
            Action::StageHunk(path, hunk) => self.run_local("Stage hunk", |s| s.repo.stage_hunk(&path, hunk)),
            Action::UnstageHunk(path, hunk) => self.run_local("Unstage hunk", |s| s.repo.unstage_hunk(&path, hunk)),
            Action::DiscardHunk(path, hunk) => self.run_local("Discard hunk", |s| s.repo.discard_hunk(&path, hunk)),
            Action::IgnorePattern(pattern) => {
                self.run_local(&format!("Add '{pattern}' to .gitignore"), |s| s.repo.ignore_path(&pattern))
            }
            Action::ResolveConflict { path, ours } => self.run_local(&format!("Resolve {path}"), |s| {
                cli::checkout_side(s.repo.workdir(), &path, ours).run()?;
                s.repo.stage_path(&path)
            }),
            Action::MarkResolved(path) => {
                self.run_local(&format!("Mark {path} resolved"), |s| s.repo.stage_path(&path))
            }
            Action::SaveMergeResolution => self.save_merge_resolution(),
            Action::Commit { amend } => self.commit(amend),

            // Branches ----------------------------------------------------------
            Action::CheckoutBranch(name) => {
                self.run_local(&format!("Check out {name}"), |s| s.repo.checkout_branch(&name))
            }
            Action::CheckoutRemoteBranch(name) => self.run_local(&format!("Check out {name}"), |s| {
                s.repo.checkout_remote_branch(&name).map(|_| ())
            }),
            Action::CheckoutCommit(id) => {
                self.run_local(&format!("Check out {}", short_oid(id)), |s| s.repo.checkout_commit(id))
            }
            Action::CreateBranch { name, start, checkout } => self.run_local(&format!("Create branch {name}"), |s| {
                s.repo.create_branch(&name, start, checkout)
            }),
            Action::RenameBranch { old, new } => {
                self.run_local(&format!("Rename {old} to {new}"), |s| s.repo.rename_branch(&old, &new))
            }
            Action::DeleteBranch(name) => {
                self.run_local(&format!("Delete branch {name}"), |s| s.repo.delete_branch(&name))
            }
            Action::SetUpstream { branch, upstream } => self.run_local(&format!("Set upstream of {branch}"), |s| {
                s.repo.set_upstream(&branch, upstream.as_deref())
            }),
            Action::DeleteRemoteBranch(name) => {
                let Some(path) = self.repo_path() else { return };
                match cli::delete_remote_branch(&path, &name) {
                    Ok(command) => self.run_git(ctx, &format!("Delete {name}"), command),
                    Err(error) => self.report_error("Delete remote branch", error),
                }
            }
            Action::MergeBranch(name) => self.git(ctx, &format!("Merge {name}"), |p| cli::merge(p, &name)),
            Action::RebaseOnto(name) => self.git(ctx, &format!("Rebase onto {name}"), |p| cli::rebase(p, &name)),

            // Remotes -----------------------------------------------------------
            Action::Fetch => self.git(ctx, "Fetch", cli::fetch_all),
            Action::Pull => {
                let rebase = self.settings.pull_with_rebase;
                self.git(ctx, "Pull", |p| cli::pull(p, rebase));
            }
            Action::Push { force } => self.push(ctx, force),
            Action::AddRemote { name, url } => {
                self.run_local(&format!("Add remote {name}"), |s| s.repo.add_remote(&name, &url))
            }
            Action::RemoveRemote(name) => {
                self.run_local(&format!("Remove remote {name}"), |s| s.repo.remove_remote(&name))
            }

            // History -----------------------------------------------------------
            Action::SelectCommit(id) => {
                let result = self.repo.as_mut().map(|s| s.select_commit(id));
                if let Some(Err(error)) = result {
                    self.report_error("Could not load commit", error);
                }
            }
            Action::SelectCommitFile(index) => self.with_state(|s| s.history.selected_file = index),
            Action::Compare { base, head } => {
                self.view = View::Review;
                self.with_state(|s| s.review.set_branches(&s.repo, base, head));
            }
            Action::LoadMoreHistory => {
                let all_refs = self.settings.history_all_branches;
                let result = self.repo.as_mut().map(|s| s.load_more_history(all_refs));
                if let Some(Err(error)) = result {
                    self.report_error("Could not load history", error);
                }
            }
            Action::CherryPick(id) => {
                let sha = id.to_string();
                self.git(ctx, &format!("Cherry-pick {}", short_oid(id)), |p| cli::cherry_pick(p, &sha));
            }
            Action::Revert(id) => {
                let sha = id.to_string();
                self.git(ctx, &format!("Revert {}", short_oid(id)), |p| cli::revert(p, &sha));
            }
            Action::Reset(id, mode) => {
                self.run_local(&format!("Reset to {}", short_oid(id)), |s| s.repo.reset(id, mode))
            }
            Action::AbortOperation => self.abort_operation(ctx),
            Action::ContinueOperation => self.continue_operation(ctx),

            // Tags --------------------------------------------------------------
            Action::CreateTag { name, target, message } => self.run_local(&format!("Create tag {name}"), |s| {
                s.repo.create_tag(&name, target, Some(&message))
            }),
            Action::DeleteTag(name) => self.run_local(&format!("Delete tag {name}"), |s| s.repo.delete_tag(&name)),
            Action::PushTag(name) => {
                let remote = self.default_remote().unwrap_or_else(|| "origin".to_owned());
                self.git(ctx, &format!("Push tag {name}"), |p| cli::push_tag(p, &remote, &name));
            }

            // Stashes -----------------------------------------------------------
            Action::StashSave { message, include_untracked } => self.run_local("Stash changes", |s| {
                s.repo.stash_save(&message, include_untracked)
            }),
            Action::StashApply(index) => self.run_local(&format!("Apply stash@{{{index}}}"), |s| s.repo.stash_apply(index)),
            Action::StashPop(index) => self.run_local(&format!("Pop stash@{{{index}}}"), |s| s.repo.stash_pop(index)),
            Action::StashDrop(index) => self.run_local(&format!("Drop stash@{{{index}}}"), |s| s.repo.stash_drop(index)),
            Action::ShowStash(id) => {
                self.view = View::History;
                self.apply_repo_action(ctx, Action::SelectCommit(id));
            }

            // Files and the OS --------------------------------------------------
            Action::Blame(path) => self.show_blame(path),
            Action::OpenFile(path) => self.with_workdir_path(Some(&path), platform::open_with_default_app),
            Action::RevealInFileManager(path) => {
                self.with_workdir_path(path.as_deref(), platform::reveal_in_file_manager)
            }
            Action::OpenTerminal => self.with_workdir_path(None, platform::open_terminal),

            // Handled in `apply`.
            _ => {}
        }
    }

    fn with_state(&mut self, f: impl FnOnce(&mut RepoState)) {
        if let Some(state) = self.repo.as_mut() {
            f(state);
        }
    }

    /// Starts a CLI command built from the repository path.
    fn git(&mut self, ctx: &egui::Context, label: &str, build: impl FnOnce(&Path) -> GitCommand) {
        if let Some(path) = self.repo_path() {
            let command = build(&path);
            self.run_git(ctx, label, command);
        }
    }

    fn with_workdir_path(&mut self, relative: Option<&str>, open: impl FnOnce(&Path) -> Result<()>) {
        let Some(root) = self.repo_path() else { return };
        let target = relative.map(|r| root.join(r)).unwrap_or(root);
        if let Err(error) = open(&target) {
            self.report_error("Could not open", error);
        }
    }

    /// Saves the merge tool's output, then moves on to the next conflict.
    fn save_merge_resolution(&mut self) {
        let Some(state) = self.repo.as_mut() else { return };
        match state.save_merge() {
            Ok(path) => {
                self.notify(format!("Resolved {path}"));
                self.refresh();
                if let Some(state) = self.repo.as_mut()
                    && let Some(next) = state.status.conflicted.first().map(|c| c.path.clone())
                {
                    state.select_change(ChangeSelection::Conflict(next));
                }
            }
            Err(error) => self.report_error("Could not save the resolution", error),
        }
    }

    fn commit(&mut self, amend: bool) {
        let Some(state) = self.repo.as_mut() else { return };
        let message = state.message.full_text();
        match state.repo.commit(&message, amend) {
            Ok(id) => {
                state.message.clear();
                let verb = if amend { "Amended" } else { "Committed" };
                let summary = message.lines().next().unwrap_or_default().to_owned();
                self.notify(format!("{verb} {} {summary}", short_oid(id)));
                self.refresh();
            }
            Err(error) => self.report_error("Commit failed", error),
        }
    }

    fn default_remote(&self) -> Option<String> {
        let state = self.repo.as_ref()?;
        let upstream_remote = state
            .current_branch()
            .and_then(|b| b.upstream.as_ref())
            .and_then(|u| u.split_once('/').map(|(remote, _)| remote.to_owned()));
        upstream_remote
            .or_else(|| state.remotes.iter().find(|r| r.name == "origin").map(|r| r.name.clone()))
            .or_else(|| state.remotes.first().map(|r| r.name.clone()))
    }

    fn push(&mut self, ctx: &egui::Context, force: bool) {
        let Some(state) = self.repo.as_ref() else { return };
        let Some(branch) = state.current_branch().cloned() else {
            self.report_error("Push", "Check out a branch before pushing");
            return;
        };
        let Some(remote) = self.default_remote() else {
            self.report_error("Push", "Add a remote first");
            return;
        };
        let label = if branch.upstream.is_some() { "Push".to_owned() } else { format!("Publish {}", branch.name) };
        self.git(ctx, &label, |p| cli::push(p, &branch.name, &remote, branch.upstream.is_some(), force));
    }

    fn abort_operation(&mut self, ctx: &egui::Context) {
        let Some(operation) = self.repo.as_ref().map(|s| s.operation) else { return };
        if let Some(command) = operation.abort_command() {
            self.git(ctx, &format!("Abort {command}"), |p| cli::abort(p, command));
        }
    }

    fn continue_operation(&mut self, ctx: &egui::Context) {
        let Some(operation) = self.repo.as_ref().map(|s| s.operation) else { return };
        match operation {
            RepoOperation::Merge => {
                self.view = View::Changes;
                self.notify("Commit to finish the merge");
            }
            other => {
                if let Some(command) = other.abort_command() {
                    self.git(ctx, &format!("Continue {command}"), |p| cli::continue_operation(p, command));
                }
            }
        }
    }

    fn start_clone(&mut self, ctx: &egui::Context, url: &str, destination: PathBuf) {
        let parent = destination.parent().map(Path::to_path_buf).unwrap_or_default();
        if let Err(error) = std::fs::create_dir_all(&parent) {
            self.report_error("Clone", error);
            return;
        }
        let command = cli::clone(url, &destination);
        self.log(format!("$ {}", command.display()), false);
        self.jobs.spawn(ctx, format!("Clone {url}"), command, OnSuccess::OpenRepository, Some(destination));
    }

    fn show_blame(&mut self, path: String) {
        let Some(state) = self.repo.as_mut() else { return };
        let is_untracked = state
            .status
            .unstaged
            .iter()
            .any(|c| c.path == path && c.kind == ChangeKind::Untracked);
        if is_untracked {
            self.report_error("Blame", anyhow!("'{path}' is not tracked yet"));
            return;
        }
        match state.repo.blame(&path) {
            Ok(lines) => state.blame = Some(BlameView { path, lines }),
            Err(error) => self.report_error("Blame", error),
        }
    }

    /// Reloads when the window regains focus, so edits made elsewhere show up.
    fn refresh_on_focus(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        if focused && !self.window_was_focused && !self.jobs.is_busy() {
            self.refresh();
        }
        self.window_was_focused = focused;
    }
}

impl eframe::App for SuperGitApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        for job in self.jobs.poll() {
            self.log(format!("{} ({})", job.label, job.command), false);
            self.finish_job(ctx, job);
        }
        self.refresh_on_focus(ctx);
        if self.settings.dark_mode != self.applied_dark_mode {
            theme::apply(ctx, self.settings.dark_mode);
            self.applied_dark_mode = self.settings.dark_mode;
        }
        if let Some(state) = self.repo.as_mut() {
            state.conflict_check.poll();
            if state.conflict_check.is_running() {
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
            }
        }
        // Keep the spinner animating while background work runs.
        if self.jobs.is_busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut actions = Vec::new();
        self.collect_shortcuts(&ctx, &mut actions);
        self.draw(ui, &mut actions);
        self.draw_overlays(&ctx, &mut actions);
        for action in actions {
            self.apply(&ctx, action);
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.settings.save(storage);
    }
}
