//! Modal dialogs. Each variant carries its own form state; submitting a
//! dialog turns it into an [`Action`].

use std::path::PathBuf;

use egui::{Id, Key, Modal, Modifiers, RichText, TextEdit, Ui};
use git2::Oid;

use crate::actions::Action;
use crate::git::ResetMode;
use crate::ui::theme;

#[derive(Debug, Clone)]
pub enum Dialog {
    Clone { url: String, parent_folder: String, folder_name: String },
    CreateBranch { name: String, start: Option<Oid>, start_label: String, checkout: bool },
    RenameBranch { old: String, new: String },
    CreateTag { name: String, target: Oid, target_label: String, message: String },
    Stash { message: String, include_untracked: bool },
    AddRemote { name: String, url: String },
    Reset { target: Oid, target_label: String, mode: ResetMode },
    Confirm { title: String, message: String, confirm_label: String, action: Box<Action> },
    Shortcuts,
}

impl Dialog {
    pub fn clone_repository() -> Self {
        let parent = dirs::home_dir().map(|h| h.display().to_string()).unwrap_or_default();
        Dialog::Clone { url: String::new(), parent_folder: parent, folder_name: String::new() }
    }

    pub fn confirm(title: &str, message: impl Into<String>, confirm_label: &str, action: Action) -> Self {
        Dialog::Confirm {
            title: title.to_owned(),
            message: message.into(),
            confirm_label: confirm_label.to_owned(),
            action: Box::new(action),
        }
    }
}

/// What happened to the dialog this frame.
pub enum DialogOutcome {
    Open,
    Closed,
    Submitted(Action),
}

pub fn show(ctx: &egui::Context, dialog: &mut Dialog, just_opened: &mut bool) -> DialogOutcome {
    let focus_first = std::mem::take(just_opened);
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        return DialogOutcome::Closed;
    }

    let width = if matches!(dialog, Dialog::Shortcuts) { 520.0 } else { 440.0 };
    let response = Modal::new(Id::unique("supergit-dialog")).show(ctx, |ui| {
        ui.set_width(width);
        match dialog {
            Dialog::Clone { url, parent_folder, folder_name } => {
                clone_form(ui, url, parent_folder, folder_name, focus_first)
            }
            Dialog::CreateBranch { name, start, start_label, checkout } => {
                create_branch_form(ui, name, *start, start_label, checkout, focus_first)
            }
            Dialog::RenameBranch { old, new } => rename_branch_form(ui, old, new, focus_first),
            Dialog::CreateTag { name, target, target_label, message } => {
                create_tag_form(ui, name, *target, target_label, message, focus_first)
            }
            Dialog::Stash { message, include_untracked } => {
                stash_form(ui, message, include_untracked, focus_first)
            }
            Dialog::AddRemote { name, url } => add_remote_form(ui, name, url, focus_first),
            Dialog::Reset { target, target_label, mode } => reset_form(ui, *target, target_label, mode),
            Dialog::Confirm { title, message, confirm_label, action } => {
                confirm_form(ui, title, message, confirm_label, action)
            }
            Dialog::Shortcuts => shortcuts_view(ui),
        }
    });
    if let Some(outcome) = response.inner {
        return outcome;
    }
    if response.should_close() { DialogOutcome::Closed } else { DialogOutcome::Open }
}

// ----------------------------------------------------------------------------
// Forms. Each returns `Some` once the user submits or cancels.

type FormResult = Option<DialogOutcome>;

fn clone_form(
    ui: &mut Ui,
    url: &mut String,
    parent: &mut String,
    name: &mut String,
    focus_first: bool,
) -> FormResult {
    ui.heading("Clone repository");
    ui.add_space(6.0);
    ui.label("Repository URL");
    let url_edit = ui.add(
        TextEdit::singleline(url)
            .hint_text("https://github.com/user/repo.git or git@host:user/repo.git")
            .desired_width(f32::INFINITY),
    );
    if focus_first {
        url_edit.request_focus();
    }
    if url_edit.changed() {
        *name = folder_name_from_url(url);
    }
    ui.label("Clone into");
    ui.horizontal(|ui| {
        ui.add(TextEdit::singleline(parent).desired_width(340.0));
        if ui.button("Browse…").clicked()
            && let Some(folder) = rfd::FileDialog::new().set_directory(&*parent).pick_folder()
        {
            *parent = folder.display().to_string();
        }
    });
    ui.label("Folder name");
    ui.add(TextEdit::singleline(name).desired_width(f32::INFINITY));

    let destination = PathBuf::from(&*parent).join(name.trim());
    ui.weak(format!("Will clone to {}", destination.display()));
    let exists = destination.exists() && !name.trim().is_empty();
    if exists {
        ui.colored_label(ui.visuals().warn_fg_color, "That folder already exists");
    }

    let valid = !url.trim().is_empty() && !name.trim().is_empty() && !exists;
    buttons(ui, "Clone", valid, true, || Action::Clone {
        url: url.trim().to_owned(),
        destination: destination.clone(),
    })
}

fn create_branch_form(
    ui: &mut Ui,
    name: &mut String,
    start: Option<Oid>,
    start_label: &str,
    checkout: &mut bool,
    focus_first: bool,
) -> FormResult {
    ui.heading("Create branch");
    ui.weak(format!("Starting from {start_label}"));
    ui.add_space(6.0);
    let edit = ui.add(TextEdit::singleline(name).hint_text("feature/my-change").desired_width(f32::INFINITY));
    if focus_first {
        edit.request_focus();
    }
    ui.checkbox(checkout, "Switch to the new branch");
    let valid = is_valid_ref_name(name);
    buttons(ui, "Create", valid, true, || Action::CreateBranch {
        name: name.trim().to_owned(),
        start,
        checkout: *checkout,
    })
}

fn rename_branch_form(ui: &mut Ui, old: &str, new: &mut String, focus_first: bool) -> FormResult {
    ui.heading(format!("Rename branch '{old}'"));
    ui.add_space(6.0);
    let edit = ui.add(TextEdit::singleline(new).desired_width(f32::INFINITY));
    if focus_first {
        edit.request_focus();
    }
    let valid = is_valid_ref_name(new) && new.trim() != old;
    buttons(ui, "Rename", valid, true, || Action::RenameBranch {
        old: old.to_owned(),
        new: new.trim().to_owned(),
    })
}

fn create_tag_form(
    ui: &mut Ui,
    name: &mut String,
    target: Oid,
    target_label: &str,
    message: &mut String,
    focus_first: bool,
) -> FormResult {
    ui.heading("Create tag");
    ui.weak(format!("On {target_label}"));
    ui.add_space(6.0);
    ui.label("Tag name");
    let name_edit = ui.add(TextEdit::singleline(name).hint_text("v1.0.0").desired_width(f32::INFINITY));
    if focus_first {
        name_edit.request_focus();
    }
    ui.label("Message (optional, makes an annotated tag)");
    let msg_edit = ui.add(TextEdit::multiline(message).desired_rows(3).desired_width(f32::INFINITY));
    let valid = is_valid_ref_name(name);
    // Allow plain Enter unless typing in the multiline message box; Cmd/Ctrl+Enter always submits.
    let submit_on_enter = !msg_edit.has_focus();
    buttons(ui, "Create tag", valid, submit_on_enter, || Action::CreateTag {
        name: name.trim().to_owned(),
        target,
        message: message.clone(),
    })
}

fn stash_form(ui: &mut Ui, message: &mut String, include_untracked: &mut bool, focus_first: bool) -> FormResult {
    ui.heading("Stash changes");
    ui.add_space(6.0);
    let edit = ui.add(TextEdit::singleline(message).hint_text("Message (optional)").desired_width(f32::INFINITY));
    if focus_first {
        edit.request_focus();
    }
    ui.checkbox(include_untracked, "Include untracked files");
    buttons(ui, "Stash", true, true, || Action::StashSave {
        message: message.trim().to_owned(),
        include_untracked: *include_untracked,
    })
}

fn add_remote_form(ui: &mut Ui, name: &mut String, url: &mut String, focus_first: bool) -> FormResult {
    ui.heading("Add remote");
    ui.add_space(6.0);
    ui.label("Name");
    let name_edit = ui.add(TextEdit::singleline(name).hint_text("origin").desired_width(f32::INFINITY));
    if focus_first {
        name_edit.request_focus();
    }
    ui.label("URL");
    ui.add(TextEdit::singleline(url).desired_width(f32::INFINITY));
    let valid = is_valid_ref_name(name) && !url.trim().is_empty();
    buttons(ui, "Add", valid, true, || Action::AddRemote {
        name: name.trim().to_owned(),
        url: url.trim().to_owned(),
    })
}

fn reset_form(ui: &mut Ui, target: Oid, target_label: &str, mode: &mut ResetMode) -> FormResult {
    ui.heading("Reset current branch");
    ui.label(format!("Move the current branch to {target_label}."));
    ui.add_space(6.0);
    ui.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::Num1) {
            *mode = ResetMode::Soft;
        } else if i.consume_key(Modifiers::NONE, Key::Num2) {
            *mode = ResetMode::Mixed;
        } else if i.consume_key(Modifiers::NONE, Key::Num3) {
            *mode = ResetMode::Hard;
        } else if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
            *mode = match *mode {
                ResetMode::Soft => ResetMode::Mixed,
                ResetMode::Mixed | ResetMode::Hard => ResetMode::Hard,
            };
        } else if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
            *mode = match *mode {
                ResetMode::Soft | ResetMode::Mixed => ResetMode::Soft,
                ResetMode::Hard => ResetMode::Mixed,
            };
        }
    });
    for (idx, option) in [ResetMode::Soft, ResetMode::Mixed, ResetMode::Hard].into_iter().enumerate() {
        ui.radio_value(mode, option, format!("{}. {}", idx + 1, option.label()));
    }
    if *mode == ResetMode::Hard {
        ui.colored_label(ui.visuals().error_fg_color, "Uncommitted changes will be lost permanently.");
    }
    let mode = *mode;
    buttons(ui, "Reset", true, true, || Action::Reset(target, mode))
}

fn confirm_form(ui: &mut Ui, title: &str, message: &str, confirm_label: &str, action: &Action) -> FormResult {
    ui.heading(title);
    ui.add_space(4.0);
    ui.label(message);
    buttons(ui, confirm_label, true, true, || action.clone())
}

fn shortcuts_view(ui: &mut Ui) -> FormResult {
    ui.heading("Keyboard shortcuts");
    ui.add_space(6.0);

    let sections: &[(&str, Vec<(String, &str)>)] = &[
        (
            "Global",
            vec![
                (theme::cmd_shortcut("O"), "Open repository"),
                (format!("{} / F5", theme::cmd_shortcut("R")), "Refresh repository"),
                (theme::cmd_shortcut("K"), "Command palette (views, branches, conflicts…)"),
                (theme::cmd_shortcut("1"), "Changes view"),
                (theme::cmd_shortcut("2"), "Commit graph"),
                (theme::cmd_shortcut("3"), "Review (compare branches)"),
                (theme::cmd_shortcut("4"), "Code map"),
                (theme::cmd_shortcut("N"), "New branch"),
                (theme::cmd_shortcut("D"), "Toggle Unified / Side-by-side diff"),
                (theme::cmd_shortcut("J"), "Toggle Git output panel"),
                (theme::cmd_shortcut("F"), "Search commit history"),
                (theme::shift_cmd_shortcut("F"), "Fetch all remotes"),
                (theme::shift_cmd_shortcut("L"), "Pull from upstream"),
                (theme::shift_cmd_shortcut("P"), "Push to upstream"),
                (theme::shift_cmd_shortcut("S"), "Stash changes"),
                ("?".to_owned(), "Show keyboard shortcuts"),
            ],
        ),
        (
            "Changes view",
            vec![
                ("↑ / ↓  or  k / j".to_owned(), "Select previous / next file"),
                ("Space  or  s".to_owned(), "Stage / unstage selected file"),
                ("Shift+S / Shift+U".to_owned(), "Stage all / Unstage all"),
                ("d  or  Delete".to_owned(), "Discard selected unstaged file"),
                ("c".to_owned(), "Focus commit message"),
                ("a".to_owned(), "Toggle Amend last commit"),
                (format!("{}+Enter", if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" }), "Commit staged changes"),
                ("Esc".to_owned(), "Leave commit box"),
            ],
        ),
        (
            "History view",
            vec![
                ("↑ / ↓  or  k / j".to_owned(), "Select previous / next commit"),
                ("← / →  or  h / l".to_owned(), "Select previous / next changed file"),
                ("PgUp / PgDn".to_owned(), "Jump 15 commits"),
                ("/".to_owned(), "Focus commit search"),
                ("Esc".to_owned(), "Clear or leave search"),
            ],
        ),
        (
            "Merge tool",
            vec![
                ("n / p".to_owned(), "Next / previous conflict"),
                ("1 / 2".to_owned(), "Toggle taking A (current) / B (incoming)"),
                (theme::cmd_shortcut("S"), "Save output and mark resolved"),
            ],
        ),
        (
            "Review view",
            vec![
                ("↑ / ↓  or  k / j".to_owned(), "Previous / next file"),
                ("v".to_owned(), "Mark viewed and jump to the next unviewed file"),
            ],
        ),
        (
            "Code map",
            vec![
                ("Drag / scroll".to_owned(), "Pan"),
                (format!("Pinch or {}+scroll", if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" }), "Zoom"),
                ("Click".to_owned(), "Select a file and highlight its imports"),
            ],
        ),
        (
            "Dialogs & Windows",
            vec![
                ("Tab / Shift+Tab".to_owned(), "Move between controls"),
                ("Enter".to_owned(), "Confirm dialog"),
                ("Esc".to_owned(), "Close dialog or Blame window"),
            ],
        ),
    ];

    egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
        for (title, rows) in sections {
            ui.label(RichText::new(*title).strong());
            egui::Grid::new(("shortcuts", *title))
                .num_columns(2)
                .spacing([20.0, 3.0])
                .min_col_width(150.0)
                .show(ui, |ui| {
                    for (keys, desc) in rows {
                        ui.label(RichText::new(keys).monospace().strong());
                        ui.label(*desc);
                        ui.end_row();
                    }
                });
            ui.add_space(8.0);
        }
    });

    ui.add_space(6.0);
    let mut outcome = None;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Close").clicked()
                || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
            {
                outcome = Some(DialogOutcome::Closed);
            }
        });
    });
    outcome
}

/// Cancel / confirm row shared by every dialog.
fn buttons(
    ui: &mut Ui,
    confirm_label: &str,
    enabled: bool,
    submit_on_enter: bool,
    action: impl FnOnce() -> Action,
) -> FormResult {
    ui.add_space(10.0);
    let mut outcome = None;
    let mut cancel_focused = false;
    let mut confirmed = false;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let confirm = egui::Button::new(RichText::new(confirm_label).strong());
            if ui.add_enabled(enabled, confirm).clicked() {
                confirmed = true;
                return;
            }
            let cancel = ui.button("Cancel");
            cancel_focused = cancel.has_focus();
            if cancel.clicked() {
                outcome = Some(DialogOutcome::Closed);
            }
        });
    });
    if confirmed {
        return Some(DialogOutcome::Submitted(action()));
    }
    if outcome.is_some() {
        return outcome;
    }
    if enabled && !cancel_focused {
        let cmd_enter = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
        let plain_enter = submit_on_enter && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        if cmd_enter || plain_enter {
            return Some(DialogOutcome::Submitted(action()));
        }
    }
    None
}

fn folder_name_from_url(url: &str) -> String {
    url.trim()
        .trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()
        .unwrap_or_default()
        .trim_end_matches(".git")
        .to_owned()
}

/// A light check that mirrors the most common `git check-ref-format` rules.
fn is_valid_ref_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty()
        && !name.starts_with(['-', '/', '.'])
        && !name.ends_with(['/', '.'])
        && !name.ends_with(".lock")
        && !name.contains("..")
        && !name.contains("//")
        && !name.contains("@{")
        && !name.chars().any(|c| c.is_whitespace() || c.is_control() || "~^:?*[\\".contains(c))
}
