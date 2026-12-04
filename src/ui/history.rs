//! The "History" view: commit graph and list on top; the selected commit's
//! details, changed files and diff below.

use egui::{Key, Modifiers, RichText, ScrollArea, TextEdit, Ui};

use crate::actions::Action;
use crate::git::{CommitInfo, short_oid};
use crate::settings::DiffMode;
use crate::state::RepoState;
use crate::ui::dialogs::Dialog;
use crate::ui::diff_view::{self, HunkControls};
use crate::ui::icons::{self, Icon};
use crate::ui::{commit_graph, theme};

pub fn show(
    ui: &mut Ui,
    state: &mut RepoState,
    diff_mode: DiffMode,
    all_branches: &mut bool,
    allow_keyboard: bool,
    actions: &mut Vec<Action>,
) {
    if allow_keyboard {
        handle_keyboard(ui, state, actions);
    }
    toolbar(ui, state, all_branches, actions);
    ui.separator();

    let available = ui.available_height();
    let list_height = (available * 0.45).max(160.0);
    let max_list_height = (available - 120.0).max(101.0);
    egui::Panel::top("history-list")
        .resizable(true)
        .default_size(list_height)
        .size_range(100.0..=max_list_height)
        .show(ui, |ui| commit_graph::show(ui, state, actions));

    egui::CentralPanel::default().show(ui, |ui| commit_details(ui, state, diff_mode, actions));
}

fn handle_keyboard(ui: &mut Ui, state: &mut RepoState, actions: &mut Vec<Action>) {
    if ui.ctx().egui_wants_keyboard_input() {
        return;
    }

    let visible = state.history.visible_indices();
    let selected_id = state.history.selected.as_ref().map(|c| c.id);
    let current_pos = selected_id
        .and_then(|id| visible.iter().position(|&idx| state.history.commits[idx].id == id));

    let mut next_pos: Option<usize> = None;
    let mut file_delta: i32 = 0;
    let mut focus_search = false;

    ui.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::Slash) {
            focus_search = true;
            return;
        }
        if !visible.is_empty() {
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) || i.consume_key(Modifiers::NONE, Key::J) {
                next_pos = Some(match current_pos {
                    Some(pos) => (pos + 1).min(visible.len() - 1),
                    None => 0,
                });
            } else if i.consume_key(Modifiers::NONE, Key::ArrowUp) || i.consume_key(Modifiers::NONE, Key::K) {
                next_pos = Some(match current_pos {
                    Some(pos) => pos.saturating_sub(1),
                    None => 0,
                });
            } else if i.consume_key(Modifiers::NONE, Key::PageDown) {
                next_pos = Some(match current_pos {
                    Some(pos) => (pos + 15).min(visible.len() - 1),
                    None => 0,
                });
            } else if i.consume_key(Modifiers::NONE, Key::PageUp) {
                next_pos = Some(match current_pos {
                    Some(pos) => pos.saturating_sub(15),
                    None => 0,
                });
            } else if i.consume_key(Modifiers::NONE, Key::Home) {
                next_pos = Some(0);
            } else if i.consume_key(Modifiers::NONE, Key::End) {
                next_pos = Some(visible.len() - 1);
            }
        }
        if i.consume_key(Modifiers::NONE, Key::ArrowRight)
            || i.consume_key(Modifiers::NONE, Key::L)
            || i.consume_key(Modifiers::NONE, Key::CloseBracket)
        {
            file_delta = 1;
        } else if i.consume_key(Modifiers::NONE, Key::ArrowLeft)
            || i.consume_key(Modifiers::NONE, Key::H)
            || i.consume_key(Modifiers::NONE, Key::OpenBracket)
        {
            file_delta = -1;
        }
    });

    if focus_search {
        ui.ctx().memory_mut(|m| m.request_focus(search_input_id()));
    }

    if let Some(pos) = next_pos
        && let Some(&commit_idx) = visible.get(pos)
    {
        state.history.scroll_to_selected = true;
        actions.push(Action::SelectCommit(state.history.commits[commit_idx].id));
    }

    if file_delta != 0 && !state.history.files.is_empty() {
        let len = state.history.files.len();
        let next_file = if file_delta > 0 {
            (state.history.selected_file + 1).min(len - 1)
        } else {
            state.history.selected_file.saturating_sub(1)
        };
        if next_file != state.history.selected_file {
            actions.push(Action::SelectCommitFile(next_file));
        }
    }
}

fn toolbar(ui: &mut Ui, state: &mut RepoState, all_branches: &mut bool, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        icons::inline(ui, Icon::Search, 14.0, ui.visuals().weak_text_color());
        let search_resp = ui.add(
            TextEdit::singleline(&mut state.history.search)
                .id(search_input_id())
                .hint_text("Search message, author or SHA (/)")
                .desired_width(280.0),
        );
        if search_resp.has_focus() {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                if !state.history.search.is_empty() {
                    state.history.search.clear();
                } else {
                    ui.ctx().memory_mut(|m| m.surrender_focus(search_input_id()));
                }
            } else if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                ui.ctx().memory_mut(|m| m.surrender_focus(search_input_id()));
                if let Some(&first_idx) = state.history.visible_indices().first() {
                    state.history.scroll_to_selected = true;
                    actions.push(Action::SelectCommit(state.history.commits[first_idx].id));
                }
            }
        }
        if !state.history.search.is_empty()
            && icons::small_icon_button(ui, Icon::Close).on_hover_text("Clear search (Esc)").clicked()
        {
            state.history.search.clear();
        }
        if ui.checkbox(all_branches, "All branches").changed() {
            actions.push(Action::Refresh);
        }
        ui.weak(format!("{} commits", state.history.commits.len()));
        if state.history.has_more() && ui.small_button("Load more").clicked() {
            actions.push(Action::LoadMoreHistory);
        }
    });
}

pub fn search_input_id() -> egui::Id {
    egui::Id::unique("history-search-input")
}

// ----------------------------------------------------------------------------
// Commit context menu

pub(crate) fn commit_menu(ui: &mut Ui, commit: &CommitInfo, state: &RepoState, actions: &mut Vec<Action>) {
    let label = format!("{} {}", commit.short_id, truncate(&commit.summary, 40));
    if ui.button("Check out this commit (detached)").clicked() {
        actions.push(Action::CheckoutCommit(commit.id));
        ui.close();
    }
    if ui.button("Create branch here…").clicked() {
        actions.push(Action::ShowDialog(Dialog::CreateBranch {
            name: String::new(),
            start: Some(commit.id),
            start_label: label.clone(),
            checkout: true,
        }));
        ui.close();
    }
    if ui.button("Create tag here…").clicked() {
        actions.push(Action::ShowDialog(Dialog::CreateTag {
            name: String::new(),
            target: commit.id,
            target_label: label.clone(),
            message: String::new(),
        }));
        ui.close();
    }
    ui.separator();
    let is_head = state.head.commit == Some(commit.id);
    if !is_head && ui.button("Cherry-pick onto current branch").clicked() {
        actions.push(Action::CherryPick(commit.id));
        ui.close();
    }
    if ui.button("Revert commit").clicked() {
        actions.push(Action::ShowDialog(Dialog::confirm(
            "Revert commit",
            format!("Create a new commit that undoes {label}?"),
            "Revert",
            Action::Revert(commit.id),
        )));
        ui.close();
    }
    if !is_head && ui.button("Reset current branch to here…").clicked() {
        actions.push(Action::ShowDialog(Dialog::Reset {
            target: commit.id,
            target_label: label,
            mode: crate::git::ResetMode::Mixed,
        }));
        ui.close();
    }
    ui.separator();
    if ui.button("Copy SHA").clicked() {
        actions.push(Action::CopyText(commit.id.to_string()));
        ui.close();
    }
    if ui.button("Copy message").clicked() {
        actions.push(Action::CopyText(commit.message.clone()));
        ui.close();
    }
}

// ----------------------------------------------------------------------------
// Commit details

fn commit_details(ui: &mut Ui, state: &RepoState, diff_mode: DiffMode, actions: &mut Vec<Action>) {
    let Some(commit) = &state.history.selected else {
        ui.centered_and_justified(|ui| ui.weak("Select a commit to see its changes"));
        return;
    };

    egui::Panel::left("commit-files")
        .resizable(true)
        .default_size(320.0)
        .size_range(200.0..=600.0)
        .show(ui, |ui| {
            ScrollArea::vertical().id_salt("commit-info").auto_shrink(false).show(ui, |ui| {
                commit_header(ui, commit, actions);
                ui.separator();
                ui.label(RichText::new(format!("{} files changed", state.history.files.len())).strong());
                for (i, file) in state.history.files.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let color = theme::change_kind_color(file.kind, ui.visuals());
                        ui.label(RichText::new(file.kind.letter()).monospace().strong().color(color));
                        let selected = i == state.history.selected_file;
                        let response = ui.add(egui::Button::selectable(selected, &file.path).truncate());
                        if response.clicked() {
                            actions.push(Action::SelectCommitFile(i));
                        }
                        response.context_menu(|ui| {
                            crate::ui::changes::file_menu_items(ui, &file.path, true, actions);
                        });
                    });
                }
            });
        });

    egui::CentralPanel::default().show(ui, |ui| match state.history.files.get(state.history.selected_file) {
        Some(file) => diff_view::show(ui, file, diff_mode, HunkControls::None, actions),
        None => {
            ui.centered_and_justified(|ui| ui.weak("This commit changes no files"));
        }
    });
}

fn commit_header(ui: &mut Ui, commit: &CommitInfo, actions: &mut Vec<Action>) {
    ui.add(egui::Label::new(RichText::new(&commit.summary).heading()).wrap());
    let body = commit.message.trim().strip_prefix(commit.summary.trim()).unwrap_or_default().trim();
    if !body.is_empty() {
        ui.add(egui::Label::new(body).wrap().selectable(true));
    }
    ui.add_space(4.0);
    egui::Grid::new("commit-meta").num_columns(2).spacing([8.0, 2.0]).show(ui, |ui| {
        ui.weak("Commit");
        ui.horizontal(|ui| {
            ui.monospace(short_oid(commit.id));
            if ui.small_button("Copy").clicked() {
                actions.push(Action::CopyText(commit.id.to_string()));
            }
        });
        ui.end_row();
        ui.weak("Author");
        ui.label(format!("{} <{}>", commit.author_name, commit.author_email));
        ui.end_row();
        if commit.committer_name != commit.author_name {
            ui.weak("Committer");
            ui.label(&commit.committer_name);
            ui.end_row();
        }
        ui.weak("Date");
        ui.label(theme::full_date(commit.time));
        ui.end_row();
        if !commit.parents.is_empty() {
            ui.weak("Parents");
            ui.horizontal(|ui| {
                for parent in &commit.parents {
                    if ui.link(RichText::new(short_oid(*parent)).monospace()).clicked() {
                        actions.push(Action::SelectCommit(*parent));
                    }
                }
            });
            ui.end_row();
        }
    });
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        format!("{}…", text.chars().take(max).collect::<String>())
    }
}
