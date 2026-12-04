//! Menu bar, main toolbar, in-progress-operation banner and status bar.

use std::path::PathBuf;

use egui::{RichText, Ui};

use crate::actions::{Action, View};
use crate::git::RepoOperation;
use crate::settings::{DiffMode, Settings};
use crate::state::RepoState;
use crate::ui::changes::reveal_label;
use crate::ui::dialogs::Dialog;

pub fn menu_bar(ui: &mut Ui, state: Option<&RepoState>, settings: &mut Settings, actions: &mut Vec<Action>) {
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button("Repository", |ui| repository_menu(ui, state, &settings.recent_repositories, actions));
        ui.menu_button("View", |ui| view_menu(ui, settings, actions));
        if let Some(state) = state {
            ui.menu_button("Branch", |ui| branch_menu(ui, state, actions));
        }
    });
}

fn repository_menu(ui: &mut Ui, state: Option<&RepoState>, recent: &[PathBuf], actions: &mut Vec<Action>) {
    if ui.button("Open repository…    ⌘O").clicked() {
        actions.push(Action::PickRepositoryFolder);
        ui.close();
    }
    if ui.button("New repository…").clicked() {
        actions.push(Action::PickFolderToInit);
        ui.close();
    }
    if ui.button("Clone repository…").clicked() {
        actions.push(Action::ShowDialog(Dialog::clone_repository()));
        ui.close();
    }
    ui.menu_button("Open recent", |ui| {
        if recent.is_empty() {
            ui.weak("No recent repositories");
        }
        for path in recent {
            if ui.button(path.display().to_string()).clicked() {
                actions.push(Action::OpenRepository(path.clone()));
                ui.close();
            }
        }
    });
    let Some(state) = state else { return };
    ui.separator();
    if ui.button(reveal_label()).clicked() {
        actions.push(Action::RevealInFileManager(None));
        ui.close();
    }
    if ui.button("Open in terminal").clicked() {
        actions.push(Action::OpenTerminal);
        ui.close();
    }
    if ui.button("Copy repository path").clicked() {
        actions.push(Action::CopyText(state.repo.workdir().display().to_string()));
        ui.close();
    }
    ui.separator();
    if ui.button("Add remote…").clicked() {
        actions.push(Action::ShowDialog(Dialog::AddRemote { name: String::new(), url: String::new() }));
        ui.close();
    }
    if ui.button("Refresh    F5").clicked() {
        actions.push(Action::Refresh);
        ui.close();
    }
    ui.separator();
    if ui.button("Close repository").clicked() {
        actions.push(Action::CloseRepository);
        ui.close();
    }
}

fn view_menu(ui: &mut Ui, settings: &mut Settings, actions: &mut Vec<Action>) {
    if ui.button("Changes    ⌘1").clicked() {
        actions.push(Action::SetView(View::Changes));
        ui.close();
    }
    if ui.button("History    ⌘2").clicked() {
        actions.push(Action::SetView(View::History));
        ui.close();
    }
    ui.separator();
    ui.label(RichText::new("Diff layout").weak());
    ui.radio_value(&mut settings.diff_mode, DiffMode::Unified, "Unified");
    ui.radio_value(&mut settings.diff_mode, DiffMode::SideBySide, "Side by side");
    ui.separator();
    ui.checkbox(&mut settings.dark_mode, "Dark theme");
    ui.checkbox(&mut settings.show_output_panel, "Show Git output");
    ui.checkbox(&mut settings.pull_with_rebase, "Pull with rebase");
}

fn branch_menu(ui: &mut Ui, state: &RepoState, actions: &mut Vec<Action>) {
    if ui.button("New branch…").clicked() {
        actions.push(Action::ShowDialog(Dialog::CreateBranch {
            name: String::new(),
            start: None,
            start_label: state.head.label(),
            checkout: true,
        }));
        ui.close();
    }
    if let Some(name) = &state.head.branch
        && ui.button("Rename current branch…").clicked()
    {
        actions.push(Action::ShowDialog(Dialog::RenameBranch { old: name.clone(), new: name.clone() }));
        ui.close();
    }
    ui.separator();
    if ui.button("Fetch").clicked() {
        actions.push(Action::Fetch);
        ui.close();
    }
    if ui.button("Pull").clicked() {
        actions.push(Action::Pull);
        ui.close();
    }
    if ui.button("Push").clicked() {
        actions.push(Action::Push { force: false });
        ui.close();
    }
    if ui.button("Force push (with lease)…").clicked() {
        actions.push(Action::ShowDialog(Dialog::confirm(
            "Force push",
            "Overwrite the remote branch with your local one? Others' commits pushed since your last fetch are protected, but rewritten history will affect collaborators.",
            "Force push",
            Action::Push { force: true },
        )));
        ui.close();
    }
    ui.separator();
    if ui.button("Stash changes…").clicked() {
        actions.push(Action::ShowDialog(Dialog::Stash { message: String::new(), include_untracked: true }));
        ui.close();
    }
    if !state.stashes.is_empty() && ui.button("Pop latest stash").clicked() {
        actions.push(Action::StashPop(0));
        ui.close();
    }
}

pub fn main_toolbar(ui: &mut Ui, state: &RepoState, view: View, busy: bool, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(state.repo.name()).strong().size(15.0))
            .on_hover_text(state.repo.workdir().display().to_string());
        branch_switcher(ui, state, actions);
        ui.separator();

        let branch = state.current_branch();
        let (ahead, behind) = branch.map(|b| (b.ahead, b.behind)).unwrap_or_default();
        let has_remote = !state.remotes.is_empty();

        if ui.add_enabled(has_remote && !busy, egui::Button::new("⟳ Fetch")).on_hover_text("Fetch all remotes").clicked() {
            actions.push(Action::Fetch);
        }
        let pull_label = if behind > 0 { format!("⬇ Pull ({behind})") } else { "⬇ Pull".to_owned() };
        if ui.add_enabled(has_remote && !busy, egui::Button::new(pull_label)).clicked() {
            actions.push(Action::Pull);
        }
        let push_label = if ahead > 0 { format!("⬆ Push ({ahead})") } else { "⬆ Push".to_owned() };
        let push_tip = if branch.is_some_and(|b| b.upstream.is_none()) {
            "Publish this branch and set its upstream"
        } else {
            "Push to the upstream branch"
        };
        if ui
            .add_enabled(has_remote && !busy && state.head.branch.is_some(), egui::Button::new(push_label))
            .on_hover_text(push_tip)
            .clicked()
        {
            actions.push(Action::Push { force: false });
        }
        ui.separator();
        if ui.add_enabled(!state.status.is_clean(), egui::Button::new("📦 Stash")).clicked() {
            actions.push(Action::ShowDialog(Dialog::Stash { message: String::new(), include_untracked: true }));
        }
        if ui.add_enabled(!state.stashes.is_empty(), egui::Button::new("Pop")).on_hover_text("Apply and drop the latest stash").clicked() {
            actions.push(Action::StashPop(0));
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("⟲").on_hover_text("Refresh (F5)").clicked() {
                actions.push(Action::Refresh);
            }
            let change_count = state.status.unstaged.len() + state.status.staged.len() + state.status.conflicted.len();
            if ui.selectable_label(view == View::History, "History").clicked() {
                actions.push(Action::SetView(View::History));
            }
            let changes_label = if change_count > 0 { format!("Changes ({change_count})") } else { "Changes".to_owned() };
            if ui.selectable_label(view == View::Changes, changes_label).clicked() {
                actions.push(Action::SetView(View::Changes));
            }
        });
    });
}

fn branch_switcher(ui: &mut Ui, state: &RepoState, actions: &mut Vec<Action>) {
    egui::ComboBox::from_id_salt("branch-switcher")
        .selected_text(format!("⎇ {}", state.head.label()))
        .width(200.0)
        .show_ui(ui, |ui| {
            for branch in state.local_branches() {
                if ui.selectable_label(branch.is_head, &branch.name).clicked() && !branch.is_head {
                    actions.push(Action::CheckoutBranch(branch.name.clone()));
                }
            }
            ui.separator();
            if ui.button("+ New branch…").clicked() {
                actions.push(Action::ShowDialog(Dialog::CreateBranch {
                    name: String::new(),
                    start: None,
                    start_label: state.head.label(),
                    checkout: true,
                }));
            }
        });
}

/// Warning strip shown while a merge, rebase, etc. is unfinished.
pub fn operation_banner(ui: &mut Ui, state: &RepoState, actions: &mut Vec<Action>) {
    let Some(label) = state.operation.label() else { return };
    let conflicts = state.status.conflicted.len();
    egui::Frame::new()
        .fill(ui.visuals().warn_fg_color.gamma_multiply(0.18))
        .inner_margin(6.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("⚠ {label}")).strong());
                if conflicts > 0 {
                    ui.label(format!("— {conflicts} conflicted file(s). Resolve them, then stage."));
                } else if state.operation == RepoOperation::Merge {
                    ui.label("— all conflicts resolved. Commit to finish the merge.");
                } else {
                    ui.label("— press Continue when ready.");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if state.operation.abort_command().is_some() && ui.button("Abort").clicked() {
                        actions.push(Action::ShowDialog(Dialog::confirm(
                            "Abort operation",
                            "Abort and return the repository to its state before the operation started?",
                            "Abort",
                            Action::AbortOperation,
                        )));
                    }
                    let can_continue = conflicts == 0 && state.operation != RepoOperation::Merge;
                    if state.operation.abort_command().is_some()
                        && ui.add_enabled(can_continue, egui::Button::new("Continue")).clicked()
                    {
                        actions.push(Action::ContinueOperation);
                    }
                });
            });
        });
}

pub struct StatusMessage {
    pub text: String,
    pub is_error: bool,
}

pub fn status_bar(
    ui: &mut Ui,
    state: Option<&RepoState>,
    running_jobs: &[String],
    message: Option<&StatusMessage>,
    show_output: &mut bool,
) {
    ui.horizontal(|ui| {
        if let Some(state) = state {
            ui.weak(state.repo.workdir().display().to_string());
            if let Some(branch) = state.current_branch() {
                match &branch.upstream {
                    Some(upstream) => ui.weak(format!("⎇ {} → {upstream}  ↑{} ↓{}", branch.name, branch.ahead, branch.behind)),
                    None => ui.weak(format!("⎇ {} (not published)", branch.name)),
                };
            }
        }
        if !running_jobs.is_empty() {
            ui.separator();
            ui.spinner();
            ui.label(running_jobs.join(", "));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.toggle_value(show_output, "Output");
            if let Some(message) = message {
                let color = if message.is_error { ui.visuals().error_fg_color } else { ui.visuals().weak_text_color() };
                let first_line = message.text.lines().next().unwrap_or_default();
                ui.add(egui::Label::new(RichText::new(first_line).color(color)).truncate())
                    .on_hover_text(&message.text);
            }
        });
    });
}
