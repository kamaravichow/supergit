//! The "Changes" view: unstaged, staged and conflicted files, the commit box,
//! and the diff of the selected file.

use egui::{Key, Modifiers, RichText, ScrollArea, TextEdit, Ui};

use crate::actions::Action;
use crate::git::{ChangeArea, ChangeKind, FileChange, RepoOperation};
use crate::settings::DiffMode;
use crate::state::{ChangeSelection, RepoState};
use crate::ui::dialogs::Dialog;
use crate::ui::diff_view::{self, HunkControls};
use crate::ui::icons::{self, Icon};
use crate::ui::{merge_tool, theme};

pub fn commit_summary_id() -> egui::Id {
    egui::Id::unique("commit-summary-input")
}

pub fn commit_body_id() -> egui::Id {
    egui::Id::unique("commit-body-input")
}

pub fn show(
    ui: &mut Ui,
    state: &mut RepoState,
    diff_mode: DiffMode,
    allow_keyboard: bool,
    actions: &mut Vec<Action>,
) {
    if allow_keyboard {
        handle_keyboard(ui, state, actions);
    }

    egui::Panel::left("changes-list")
        .resizable(true)
        .default_size(360.0)
        .size_range(240.0..=700.0)
        .show(ui, |ui| {
            egui::Panel::bottom("commit-box").resizable(false).show(ui, |ui| {
                commit_box(ui, state, actions);
            });
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                file_lists(ui, state, actions);
            });
            state.scroll_to_selection = false;
        });

    let in_merge_tool = matches!(state.selection, Some(ChangeSelection::Conflict(_))) && state.merge.is_some();
    if in_merge_tool {
        egui::CentralPanel::default().show(ui, |ui| merge_tool::show(ui, state, allow_keyboard, actions));
        return;
    }

    egui::CentralPanel::default().show(ui, |ui| match (&state.selection, &state.working_diff) {
        (Some(selection), Some(diff)) => {
            let controls = hunk_controls(selection, diff.kind);
            diff_view::show(ui, diff, diff_mode, controls, actions);
        }
        _ => {
            let note = if state.status.is_clean() {
                "Working tree clean — nothing to commit"
            } else {
                "Select a file to see its changes (↑/↓ or j/k)"
            };
            ui.centered_and_justified(|ui| ui.weak(note));
        }
    });
}

fn all_selections(state: &RepoState) -> Vec<ChangeSelection> {
    let mut items = Vec::with_capacity(
        state.status.conflicted.len() + state.status.unstaged.len() + state.status.staged.len(),
    );
    for c in &state.status.conflicted {
        items.push(ChangeSelection::Conflict(c.path.clone()));
    }
    for c in &state.status.unstaged {
        items.push(ChangeSelection::Working(ChangeArea::Unstaged, c.path.clone()));
    }
    for c in &state.status.staged {
        items.push(ChangeSelection::Working(ChangeArea::Staged, c.path.clone()));
    }
    items
}

fn handle_keyboard(ui: &mut Ui, state: &mut RepoState, actions: &mut Vec<Action>) {
    if ui.ctx().egui_wants_keyboard_input() {
        return;
    }

    let items = all_selections(state);
    let current_idx = state
        .selection
        .as_ref()
        .and_then(|sel| items.iter().position(|item| item == sel));

    let mut next_idx: Option<usize> = None;
    let mut toggle_stage = false;
    let mut stage_all = false;
    let mut unstage_all = false;
    let mut discard_selected = false;
    let mut focus_commit = false;
    let mut toggle_amend = false;

    ui.input_mut(|i| {
        if !items.is_empty() {
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) || i.consume_key(Modifiers::NONE, Key::J) {
                next_idx = Some(match current_idx {
                    Some(idx) => (idx + 1).min(items.len() - 1),
                    None => 0,
                });
            } else if i.consume_key(Modifiers::NONE, Key::ArrowUp) || i.consume_key(Modifiers::NONE, Key::K) {
                next_idx = Some(match current_idx {
                    Some(idx) => idx.saturating_sub(1),
                    None => items.len() - 1,
                });
            } else if i.consume_key(Modifiers::NONE, Key::Home) {
                next_idx = Some(0);
            } else if i.consume_key(Modifiers::NONE, Key::End) {
                next_idx = Some(items.len() - 1);
            }
        }
        if i.consume_key(Modifiers::NONE, Key::Space) || i.consume_key(Modifiers::NONE, Key::S) {
            toggle_stage = true;
        } else if i.consume_key(Modifiers::SHIFT, Key::S) {
            stage_all = true;
        } else if i.consume_key(Modifiers::SHIFT, Key::U) {
            unstage_all = true;
        } else if i.consume_key(Modifiers::NONE, Key::D)
            || i.consume_key(Modifiers::NONE, Key::Delete)
            || i.consume_key(Modifiers::NONE, Key::Backspace)
        {
            discard_selected = true;
        } else if i.consume_key(Modifiers::NONE, Key::C) {
            focus_commit = true;
        } else if i.consume_key(Modifiers::NONE, Key::A) {
            toggle_amend = true;
        }
    });

    if let Some(idx) = next_idx
        && let Some(target) = items.get(idx)
    {
        state.scroll_to_selection = true;
        match target {
            ChangeSelection::Working(area, path) => {
                actions.push(Action::SelectChange(*area, path.clone()));
            }
            ChangeSelection::Conflict(path) => {
                actions.push(Action::SelectConflict(path.clone()));
            }
        }
    }

    if toggle_stage && let Some(ChangeSelection::Working(area, path)) = &state.selection {
        match area {
            ChangeArea::Unstaged => actions.push(Action::StageFile(path.clone())),
            ChangeArea::Staged => actions.push(Action::UnstageFile(path.clone())),
        }
    }

    if stage_all && !state.status.unstaged.is_empty() {
        actions.push(Action::StageAll);
    }
    if unstage_all && !state.status.staged.is_empty() {
        actions.push(Action::UnstageAll);
    }

    if discard_selected
        && let Some(ChangeSelection::Working(ChangeArea::Unstaged, path)) = &state.selection
        && let Some(change) = state.status.unstaged.iter().find(|c| &c.path == path)
    {
        let message = if change.kind == ChangeKind::Untracked {
            format!("Delete the untracked file '{}'? This cannot be undone.", change.path)
        } else {
            format!("Discard all unstaged changes to '{}'? This cannot be undone.", change.path)
        };
        actions.push(Action::ShowDialog(Dialog::confirm(
            "Discard changes",
            message,
            "Discard",
            Action::DiscardFile(change.clone()),
        )));
    }

    if focus_commit {
        ui.ctx().memory_mut(|m| m.request_focus(commit_summary_id()));
    }

    if toggle_amend && state.head.commit.is_some() && state.operation != RepoOperation::Merge {
        state.message.amend = !state.message.amend;
        if state.message.amend && state.message.summary.trim().is_empty()
            && let Some(previous) = state.repo.head_message()
        {
            state.message.set_from(&previous);
        }
    }
}

fn hunk_controls(selection: &ChangeSelection, kind: ChangeKind) -> HunkControls {
    match selection {
        ChangeSelection::Working(ChangeArea::Staged, _) => HunkControls::Staged,
        ChangeSelection::Working(ChangeArea::Unstaged, _) if kind == ChangeKind::Untracked => {
            HunkControls::None
        }
        ChangeSelection::Working(ChangeArea::Unstaged, _) => HunkControls::Unstaged { can_discard: true },
        ChangeSelection::Conflict(_) => HunkControls::None,
    }
}

// ----------------------------------------------------------------------------
// File lists

fn file_lists(ui: &mut Ui, state: &RepoState, actions: &mut Vec<Action>) {
    if !state.status.conflicted.is_empty() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Conflicts ({})", state.status.conflicted.len())).strong());
        });
        for change in &state.status.conflicted {
            conflict_row(ui, change, state, actions);
        }
        ui.separator();
    }

    let unstaged = &state.status.unstaged;
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("Unstaged ({})", unstaged.len())).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(!unstaged.is_empty(), egui::Button::new("Stage all").small()).clicked() {
                actions.push(Action::StageAll);
            }
            if ui.add_enabled(!unstaged.is_empty(), egui::Button::new("Discard all").small()).clicked() {
                actions.push(Action::ShowDialog(Dialog::confirm(
                    "Discard all changes",
                    "Discard every unstaged change, including untracked files? This cannot be undone.",
                    "Discard all",
                    Action::DiscardAll,
                )));
            }
        });
    });
    for change in unstaged {
        change_row(ui, change, ChangeArea::Unstaged, state, actions);
    }

    ui.add_space(8.0);
    let staged = &state.status.staged;
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("Staged ({})", staged.len())).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(!staged.is_empty(), egui::Button::new("Unstage all").small()).clicked() {
                actions.push(Action::UnstageAll);
            }
        });
    });
    for change in staged {
        change_row(ui, change, ChangeArea::Staged, state, actions);
    }
}

fn change_row(ui: &mut Ui, change: &FileChange, area: ChangeArea, state: &RepoState, actions: &mut Vec<Action>) {
    let selected = state.selection == Some(ChangeSelection::Working(area, change.path.clone()));
    ui.horizontal(|ui| {
        let (icon, tooltip) = match area {
            ChangeArea::Unstaged => (Icon::Plus, "Stage (Space / s)"),
            ChangeArea::Staged => (Icon::Minus, "Unstage (Space / s)"),
        };
        if icons::small_icon_button(ui, icon).on_hover_text(tooltip).clicked() {
            actions.push(toggle_stage_action(change, area));
        }
        kind_badge(ui, change.kind);
        let response = ui
            .add(egui::Button::selectable(selected, path_text(change)).truncate())
            .on_hover_text(format!("{} — {}", change.kind.description(), change.path));
        if selected && state.scroll_to_selection {
            response.scroll_to_me(Some(egui::Align::Center));
        }
        if response.clicked() {
            actions.push(Action::SelectChange(area, change.path.clone()));
        }
        if response.double_clicked() {
            actions.push(toggle_stage_action(change, area));
        }
        response.context_menu(|ui| change_menu(ui, change, area, actions));
    });
}

fn toggle_stage_action(change: &FileChange, area: ChangeArea) -> Action {
    match area {
        ChangeArea::Unstaged => Action::StageFile(change.path.clone()),
        ChangeArea::Staged => Action::UnstageFile(change.path.clone()),
    }
}

fn change_menu(ui: &mut Ui, change: &FileChange, area: ChangeArea, actions: &mut Vec<Action>) {
    let label = match area {
        ChangeArea::Unstaged => "Stage",
        ChangeArea::Staged => "Unstage",
    };
    if ui.button(label).clicked() {
        actions.push(toggle_stage_action(change, area));
        ui.close();
    }
    if area == ChangeArea::Unstaged && ui.button("Discard changes…").clicked() {
        let message = if change.kind == ChangeKind::Untracked {
            format!("Delete the untracked file '{}'? This cannot be undone.", change.path)
        } else {
            format!("Discard all unstaged changes to '{}'? This cannot be undone.", change.path)
        };
        actions.push(Action::ShowDialog(Dialog::confirm(
            "Discard changes",
            message,
            "Discard",
            Action::DiscardFile(change.clone()),
        )));
        ui.close();
    }
    if change.kind == ChangeKind::Untracked {
        ui.separator();
        if ui.button("Ignore this file").clicked() {
            actions.push(Action::IgnorePattern(format!("/{}", change.path)));
            ui.close();
        }
        if let Some(ext) = std::path::Path::new(&change.path).extension().and_then(|e| e.to_str())
            && ui.button(format!("Ignore all *.{ext} files")).clicked()
        {
            actions.push(Action::IgnorePattern(format!("*.{ext}")));
            ui.close();
        }
    }
    ui.separator();
    file_menu_items(ui, &change.path, change.kind != ChangeKind::Untracked && change.kind != ChangeKind::Deleted, actions);
}

/// Menu entries that apply to any file in the working tree.
pub fn file_menu_items(ui: &mut Ui, path: &str, can_blame: bool, actions: &mut Vec<Action>) {
    if ui.button("Open file").clicked() {
        actions.push(Action::OpenFile(path.to_owned()));
        ui.close();
    }
    if ui.button(reveal_label()).clicked() {
        actions.push(Action::RevealInFileManager(Some(path.to_owned())));
        ui.close();
    }
    if can_blame && ui.button("Blame").clicked() {
        actions.push(Action::Blame(path.to_owned()));
        ui.close();
    }
    if ui.button("Copy path").clicked() {
        actions.push(Action::CopyText(path.to_owned()));
        ui.close();
    }
}

pub fn reveal_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "Reveal in Finder"
    } else if cfg!(target_os = "windows") {
        "Show in Explorer"
    } else {
        "Show in file manager"
    }
}

fn conflict_row(ui: &mut Ui, change: &FileChange, state: &RepoState, actions: &mut Vec<Action>) {
    let selected = state.selection == Some(ChangeSelection::Conflict(change.path.clone()));
    ui.horizontal(|ui| {
        kind_badge(ui, ChangeKind::Conflicted);
        let response = ui.add(egui::Button::selectable(selected, path_text(change)).truncate());
        if selected && state.scroll_to_selection {
            response.scroll_to_me(Some(egui::Align::Center));
        }
        if response.clicked() {
            actions.push(Action::SelectConflict(change.path.clone()));
        }
        response.context_menu(|ui| {
            if ui.button("Use our version").clicked() {
                actions.push(Action::ResolveConflict { path: change.path.clone(), ours: true });
                ui.close();
            }
            if ui.button("Use their version").clicked() {
                actions.push(Action::ResolveConflict { path: change.path.clone(), ours: false });
                ui.close();
            }
            if ui.button("Mark as resolved (stage)").clicked() {
                actions.push(Action::MarkResolved(change.path.clone()));
                ui.close();
            }
            ui.separator();
            file_menu_items(ui, &change.path, false, actions);
        });
    });
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        if ui.small_button("Ours").on_hover_text("Keep the current branch's version").clicked() {
            actions.push(Action::ResolveConflict { path: change.path.clone(), ours: true });
        }
        if ui.small_button("Theirs").on_hover_text("Take the incoming version").clicked() {
            actions.push(Action::ResolveConflict { path: change.path.clone(), ours: false });
        }
        if ui.small_button("Resolved").on_hover_text("Stage the file as edited").clicked() {
            actions.push(Action::MarkResolved(change.path.clone()));
        }
    });
}

fn kind_badge(ui: &mut Ui, kind: ChangeKind) {
    let color = theme::change_kind_color(kind, ui.visuals());
    ui.label(RichText::new(kind.letter()).monospace().strong().color(color))
        .on_hover_text(kind.description());
}

/// File name first, then its folder, so the name survives truncation.
fn path_text(change: &FileChange) -> String {
    let (dir, name) = match change.path.rsplit_once('/') {
        Some((dir, name)) => (dir, name),
        None => ("", change.path.as_str()),
    };
    let mut text = name.to_owned();
    if !dir.is_empty() {
        text.push_str("  ");
        text.push_str(dir);
    }
    if let Some(old) = &change.old_path {
        text.push_str(&format!("  (from {old})"));
    }
    text
}

// ----------------------------------------------------------------------------
// Commit box

fn commit_box(ui: &mut Ui, state: &mut RepoState, actions: &mut Vec<Action>) {
    ui.add_space(6.0);
    let in_merge = state.operation == RepoOperation::Merge;
    let staged_count = state.status.staged.len();

    let summary_len = state.message.summary.chars().count();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Commit").strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let color = if summary_len > 72 { ui.visuals().warn_fg_color } else { ui.visuals().weak_text_color() };
            ui.label(RichText::new(format!("{summary_len}/72")).small().color(color))
                .on_hover_text("Keep the summary line under 72 characters");
        });
    });
    let summary_resp = ui.add(
        TextEdit::singleline(&mut state.message.summary)
            .id(commit_summary_id())
            .hint_text("Summary (required) — press c to focus")
            .desired_width(f32::INFINITY),
    );
    if summary_resp.has_focus() {
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            ui.ctx().memory_mut(|m| m.surrender_focus(commit_summary_id()));
        } else if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            ui.ctx().memory_mut(|m| m.request_focus(commit_body_id()));
        }
    }
    let body_resp = ui.add(
        TextEdit::multiline(&mut state.message.body)
            .id(commit_body_id())
            .hint_text("Description")
            .desired_rows(4)
            .desired_width(f32::INFINITY),
    );
    if body_resp.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        ui.ctx().memory_mut(|m| m.surrender_focus(commit_body_id()));
    }

    let can_amend = state.head.commit.is_some() && !in_merge;
    let amend_changed = ui
        .add_enabled(can_amend, egui::Checkbox::new(&mut state.message.amend, "Amend last commit"))
        .changed();
    if amend_changed && state.message.amend && state.message.summary.trim().is_empty()
        && let Some(previous) = state.repo.head_message()
    {
        state.message.set_from(&previous);
    }

    let has_content = staged_count > 0 || state.message.amend || in_merge;
    let can_commit = has_content && !state.message.summary.trim().is_empty() && state.status.conflicted.is_empty();
    let branch = state.head.label();
    let label = if state.message.amend {
        format!("Amend commit on {branch}")
    } else if staged_count == 0 {
        format!("Commit to {branch}")
    } else {
        format!("Commit {staged_count} file{} to {branch}", if staged_count == 1 { "" } else { "s" })
    };

    let button = egui::Button::new(RichText::new(label).strong()).min_size(egui::vec2(ui.available_width(), 28.0));
    let clicked = ui
        .add_enabled(can_commit, button)
        .on_hover_text(format!("{} + Enter", if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" }))
        .clicked();
    let shortcut = can_commit && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
    if clicked || shortcut {
        actions.push(Action::Commit { amend: state.message.amend });
    }
    if staged_count == 0 && !state.message.amend && !in_merge {
        ui.weak("Stage files to commit them.");
    }
    ui.add_space(6.0);
}
