//! Menu bar, main toolbar, in-progress-operation banner and status bar.

use std::path::PathBuf;

use egui::{RichText, Ui};

use crate::actions::{Action, View};
use crate::git::RepoOperation;
use crate::settings::{DiffMode, Settings};
use crate::state::RepoState;
use crate::ui::changes::reveal_label;
use crate::ui::dialogs::Dialog;
use crate::ui::icons::{self, Icon};
use crate::ui::{conflict_alert, theme};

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
    if ui.add(egui::Button::new("Open repository…").shortcut_text(theme::cmd_shortcut("O"))).clicked() {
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
    if ui.add(egui::Button::new("Refresh").shortcut_text(theme::cmd_shortcut("R"))).clicked() {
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
    for view in View::ALL {
        if ui.add(egui::Button::new(view.title()).shortcut_text(theme::cmd_shortcut(view.shortcut_digit()))).clicked() {
            actions.push(Action::SetView(view));
            ui.close();
        }
    }
    if ui.add(egui::Button::new("Command palette…").shortcut_text(theme::cmd_shortcut("K"))).clicked() {
        actions.push(Action::OpenCommandPalette);
        ui.close();
    }
    ui.separator();
    ui.label(RichText::new(format!("Diff layout ({})", theme::cmd_shortcut("D"))).weak());
    ui.radio_value(&mut settings.diff_mode, DiffMode::Unified, "Unified");
    ui.radio_value(&mut settings.diff_mode, DiffMode::SideBySide, "Side by side");
    ui.separator();
    ui.checkbox(&mut settings.dark_mode, "Dark theme");
    ui.checkbox(&mut settings.show_output_panel, format!("Show Git output ({})", theme::cmd_shortcut("J")));
    ui.checkbox(&mut settings.pull_with_rebase, "Pull with rebase");
    ui.checkbox(&mut settings.detect_conflicts, "Detect conflicts with target branch");
    ui.separator();
    if ui.add(egui::Button::new("Keyboard shortcuts…").shortcut_text("?")).clicked() {
        actions.push(Action::ShowDialog(Dialog::Shortcuts));
        ui.close();
    }
}

fn branch_menu(ui: &mut Ui, state: &RepoState, actions: &mut Vec<Action>) {
    if ui.add(egui::Button::new("New branch…").shortcut_text(theme::cmd_shortcut("N"))).clicked() {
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
    if ui.add(egui::Button::new("Fetch").shortcut_text(theme::shift_cmd_shortcut("F"))).clicked() {
        actions.push(Action::Fetch);
        ui.close();
    }
    if ui.add(egui::Button::new("Pull").shortcut_text(theme::shift_cmd_shortcut("L"))).clicked() {
        actions.push(Action::Pull);
        ui.close();
    }
    if ui.add(egui::Button::new("Push").shortcut_text(theme::shift_cmd_shortcut("P"))).clicked() {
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
    if ui.add(egui::Button::new("Stash changes…").shortcut_text(theme::shift_cmd_shortcut("S"))).clicked() {
        actions.push(Action::ShowDialog(Dialog::Stash { message: String::new(), include_untracked: true }));
        ui.close();
    }
    if !state.stashes.is_empty() && ui.button("Pop latest stash").clicked() {
        actions.push(Action::StashPop(0));
        ui.close();
    }
}

pub fn main_toolbar(ui: &mut Ui, state: &RepoState, busy: bool, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("repository").small().weak());
            ui.label(RichText::new(state.repo.name()).strong().size(15.0))
                .on_hover_text(state.repo.workdir().display().to_string());
        });
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.label(RichText::new("branch").small().weak());
            branch_switcher(ui, state, actions);
        });
        conflict_alert::show(ui, state, actions);
        ui.separator();

        let branch = state.current_branch();
        let (ahead, behind) = branch.map(|b| (b.ahead, b.behind)).unwrap_or_default();
        let has_remote = !state.remotes.is_empty();
        let can_sync = has_remote && !busy;

        if icons::tool_button(ui, Icon::Fetch, "Fetch", can_sync)
            .on_hover_text(format!("Fetch all remotes ({})", theme::shift_cmd_shortcut("F")))
            .clicked()
        {
            actions.push(Action::Fetch);
        }
        let pull_label = if behind > 0 { format!("Pull ↓{behind}") } else { "Pull".to_owned() };
        if icons::tool_button(ui, Icon::Pull, &pull_label, can_sync)
            .on_hover_text(format!("Pull from upstream ({})", theme::shift_cmd_shortcut("L")))
            .clicked()
        {
            actions.push(Action::Pull);
        }
        let push_label = if ahead > 0 { format!("Push ↑{ahead}") } else { "Push".to_owned() };
        let push_tip = if branch.is_some_and(|b| b.upstream.is_none()) {
            format!("Publish this branch and set its upstream ({})", theme::shift_cmd_shortcut("P"))
        } else {
            format!("Push to the upstream branch ({})", theme::shift_cmd_shortcut("P"))
        };
        if icons::tool_button(ui, Icon::Push, &push_label, can_sync && state.head.branch.is_some())
            .on_hover_text(push_tip)
            .clicked()
        {
            actions.push(Action::Push { force: false });
        }
        if icons::tool_button(ui, Icon::Branch, "Branch", true)
            .on_hover_text(format!("New branch ({})", theme::cmd_shortcut("N")))
            .clicked()
        {
            actions.push(Action::ShowDialog(Dialog::CreateBranch {
                name: String::new(),
                start: None,
                start_label: state.head.label(),
                checkout: true,
            }));
        }
        if icons::tool_button(ui, Icon::Stash, "Stash", !state.status.is_clean())
            .on_hover_text(format!("Stash changes ({})", theme::shift_cmd_shortcut("S")))
            .clicked()
        {
            actions.push(Action::ShowDialog(Dialog::Stash { message: String::new(), include_untracked: true }));
        }
        if icons::tool_button(ui, Icon::StashPop, "Pop", !state.stashes.is_empty())
            .on_hover_text("Apply and drop the latest stash")
            .clicked()
        {
            actions.push(Action::StashPop(0));
        }
        ui.separator();
        if icons::tool_button(ui, Icon::Terminal, "Terminal", true).on_hover_text("Open in terminal").clicked() {
            actions.push(Action::OpenTerminal);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icons::icon_button(ui, Icon::Refresh)
                .on_hover_text(format!("Refresh ({} / F5)", theme::cmd_shortcut("R")))
                .clicked()
            {
                actions.push(Action::Refresh);
            }
            let palette = icons::button(ui, Icon::Search, &format!("Search commands  {}", theme::cmd_shortcut("K")));
            if palette.on_hover_text("Jump to any view, branch, conflict or command").clicked() {
                actions.push(Action::OpenCommandPalette);
            }
        });
    });
}

fn branch_switcher(ui: &mut Ui, state: &RepoState, actions: &mut Vec<Action>) {
    icons::inline(ui, Icon::Branch, 14.0, ui.visuals().weak_text_color());
    egui::ComboBox::from_id_salt("branch-switcher")
        .selected_text(state.head.label())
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
                icons::inline(ui, Icon::Warning, 15.0, ui.visuals().warn_fg_color);
                ui.label(RichText::new(label).strong());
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
                ui.separator();
                icons::inline(ui, Icon::Branch, 13.0, ui.visuals().weak_text_color());
                match &branch.upstream {
                    Some(upstream) => ui.weak(format!("{} → {upstream}  ↑{} ↓{}", branch.name, branch.ahead, branch.behind)),
                    None => ui.weak(format!("{} (not published)", branch.name)),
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
