//! Modal dialogs. Each variant carries its own form state; submitting a
//! dialog turns it into an [`Action`].

use std::path::PathBuf;

use egui::{Id, Modal, RichText, TextEdit, Ui};
use git2::Oid;

use crate::actions::Action;
use crate::git::ResetMode;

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

pub fn show(ctx: &egui::Context, dialog: &mut Dialog) -> DialogOutcome {
    let response = Modal::new(Id::unique("supergit-dialog")).show(ctx, |ui| {
        ui.set_width(440.0);
        match dialog {
            Dialog::Clone { url, parent_folder, folder_name } => clone_form(ui, url, parent_folder, folder_name),
            Dialog::CreateBranch { name, start, start_label, checkout } => {
                create_branch_form(ui, name, *start, start_label, checkout)
            }
            Dialog::RenameBranch { old, new } => rename_branch_form(ui, old, new),
            Dialog::CreateTag { name, target, target_label, message } => {
                create_tag_form(ui, name, *target, target_label, message)
            }
            Dialog::Stash { message, include_untracked } => stash_form(ui, message, include_untracked),
            Dialog::AddRemote { name, url } => add_remote_form(ui, name, url),
            Dialog::Reset { target, target_label, mode } => reset_form(ui, *target, target_label, mode),
            Dialog::Confirm { title, message, confirm_label, action } => {
                confirm_form(ui, title, message, confirm_label, action)
            }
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

fn clone_form(ui: &mut Ui, url: &mut String, parent: &mut String, name: &mut String) -> FormResult {
    ui.heading("Clone repository");
    ui.add_space(6.0);
    ui.label("Repository URL");
    let url_edit = ui.add(
        TextEdit::singleline(url)
            .hint_text("https://github.com/user/repo.git or git@host:user/repo.git")
            .desired_width(f32::INFINITY),
    );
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
    buttons(ui, "Clone", valid, || Action::Clone { url: url.trim().to_owned(), destination: destination.clone() })
}

fn create_branch_form(
    ui: &mut Ui,
    name: &mut String,
    start: Option<Oid>,
    start_label: &str,
    checkout: &mut bool,
) -> FormResult {
    ui.heading("Create branch");
    ui.weak(format!("Starting from {start_label}"));
    ui.add_space(6.0);
    let edit = ui.add(TextEdit::singleline(name).hint_text("feature/my-change").desired_width(f32::INFINITY));
    edit.request_focus();
    ui.checkbox(checkout, "Switch to the new branch");
    let valid = is_valid_ref_name(name);
    let submit_on_enter = valid && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let action = || Action::CreateBranch { name: name.trim().to_owned(), start, checkout: *checkout };
    if submit_on_enter {
        return Some(DialogOutcome::Submitted(action()));
    }
    buttons(ui, "Create", valid, action)
}

fn rename_branch_form(ui: &mut Ui, old: &str, new: &mut String) -> FormResult {
    ui.heading(format!("Rename branch '{old}'"));
    ui.add_space(6.0);
    ui.add(TextEdit::singleline(new).desired_width(f32::INFINITY)).request_focus();
    let valid = is_valid_ref_name(new) && new.trim() != old;
    buttons(ui, "Rename", valid, || Action::RenameBranch { old: old.to_owned(), new: new.trim().to_owned() })
}

fn create_tag_form(ui: &mut Ui, name: &mut String, target: Oid, target_label: &str, message: &mut String) -> FormResult {
    ui.heading("Create tag");
    ui.weak(format!("On {target_label}"));
    ui.add_space(6.0);
    ui.label("Tag name");
    ui.add(TextEdit::singleline(name).hint_text("v1.0.0").desired_width(f32::INFINITY));
    ui.label("Message (optional, makes an annotated tag)");
    ui.add(TextEdit::multiline(message).desired_rows(3).desired_width(f32::INFINITY));
    let valid = is_valid_ref_name(name);
    buttons(ui, "Create tag", valid, || Action::CreateTag {
        name: name.trim().to_owned(),
        target,
        message: message.clone(),
    })
}

fn stash_form(ui: &mut Ui, message: &mut String, include_untracked: &mut bool) -> FormResult {
    ui.heading("Stash changes");
    ui.add_space(6.0);
    ui.add(TextEdit::singleline(message).hint_text("Message (optional)").desired_width(f32::INFINITY))
        .request_focus();
    ui.checkbox(include_untracked, "Include untracked files");
    buttons(ui, "Stash", true, || Action::StashSave {
        message: message.trim().to_owned(),
        include_untracked: *include_untracked,
    })
}

fn add_remote_form(ui: &mut Ui, name: &mut String, url: &mut String) -> FormResult {
    ui.heading("Add remote");
    ui.add_space(6.0);
    ui.label("Name");
    ui.add(TextEdit::singleline(name).hint_text("origin").desired_width(f32::INFINITY));
    ui.label("URL");
    ui.add(TextEdit::singleline(url).desired_width(f32::INFINITY));
    let valid = is_valid_ref_name(name) && !url.trim().is_empty();
    buttons(ui, "Add", valid, || Action::AddRemote { name: name.trim().to_owned(), url: url.trim().to_owned() })
}

fn reset_form(ui: &mut Ui, target: Oid, target_label: &str, mode: &mut ResetMode) -> FormResult {
    ui.heading("Reset current branch");
    ui.label(format!("Move the current branch to {target_label}."));
    ui.add_space(6.0);
    for option in [ResetMode::Soft, ResetMode::Mixed, ResetMode::Hard] {
        ui.radio_value(mode, option, option.label());
    }
    if *mode == ResetMode::Hard {
        ui.colored_label(ui.visuals().error_fg_color, "Uncommitted changes will be lost permanently.");
    }
    let mode = *mode;
    buttons(ui, "Reset", true, || Action::Reset(target, mode))
}

fn confirm_form(ui: &mut Ui, title: &str, message: &str, confirm_label: &str, action: &Action) -> FormResult {
    ui.heading(title);
    ui.add_space(4.0);
    ui.label(message);
    buttons(ui, confirm_label, true, || action.clone())
}

/// Cancel / confirm row shared by every dialog.
fn buttons(ui: &mut Ui, confirm_label: &str, enabled: bool, action: impl FnOnce() -> Action) -> FormResult {
    ui.add_space(10.0);
    let mut outcome = None;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let confirm = egui::Button::new(RichText::new(confirm_label).strong());
            if ui.add_enabled(enabled, confirm).clicked() {
                outcome = Some(DialogOutcome::Submitted(action()));
                return;
            }
            if ui.button("Cancel").clicked() {
                outcome = Some(DialogOutcome::Closed);
            }
        });
    });
    outcome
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
