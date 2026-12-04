//! The "History" view: commit graph and list on top; the selected commit's
//! details, changed files and diff below.

use egui::{
    Align2, Color32, CornerRadius, FontId, Key, Modifiers, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, TextEdit, Ui, pos2, vec2,
};

use crate::actions::Action;
use crate::git::graph::GraphRow;
use crate::git::{CommitInfo, RefLabel, short_oid};
use crate::settings::DiffMode;
use crate::state::RepoState;
use crate::ui::dialogs::Dialog;
use crate::ui::diff_view::{self, HunkControls};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;

const ROW_HEIGHT: f32 = 24.0;
const LANE_WIDTH: f32 = 14.0;
const MAX_GRAPH_LANES: usize = 16;
const META_WIDTH: f32 = 260.0;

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
        .show(ui, |ui| commit_list(ui, state, actions));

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
// Commit list

fn commit_list(ui: &mut Ui, state: &mut RepoState, actions: &mut Vec<Action>) {
    let visible = state.history.visible_indices();
    if visible.is_empty() {
        let note = if state.history.commits.is_empty() { "No commits yet" } else { "No commits match the search" };
        ui.centered_and_justified(|ui| ui.weak(note));
        return;
    }

    let show_graph = state.history.search.trim().is_empty();
    let lanes = if show_graph {
        state.history.graph.iter().map(|r| r.width).max().unwrap_or(1).min(MAX_GRAPH_LANES)
    } else {
        0
    };
    let graph_width = lanes as f32 * LANE_WIDTH + if show_graph { 10.0 } else { 0.0 };
    let selected = state.history.selected.as_ref().map(|c| c.id);

    let mut scroll = ScrollArea::vertical().id_salt("history-rows").auto_shrink(false);
    if std::mem::take(&mut state.history.scroll_to_selected)
        && let Some(sel_id) = selected
        && let Some(pos) = visible.iter().position(|&idx| state.history.commits[idx].id == sel_id)
    {
        let target_y = (pos as f32 * ROW_HEIGHT - ui.available_height() * 0.4).max(0.0);
        scroll = scroll.vertical_scroll_offset(target_y);
    }

    let history = &state.history;
    scroll.show_rows(ui, ROW_HEIGHT, visible.len(), |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for &index in &visible[range] {
            let commit = &history.commits[index];
            let graph_row = show_graph.then(|| &history.graph[index]);
            let labels = history.labels.get(&commit.id).map(Vec::as_slice).unwrap_or_default();
            let is_head = state.head.commit == Some(commit.id);
            let row = CommitRow { commit, graph_row, labels, graph_width, is_head };
            let response = row.paint(ui, selected == Some(commit.id));
            if response.clicked() {
                actions.push(Action::SelectCommit(commit.id));
            }
            response.context_menu(|ui| commit_menu(ui, commit, state, actions));
        }
    });
}

struct CommitRow<'a> {
    commit: &'a CommitInfo,
    graph_row: Option<&'a GraphRow>,
    labels: &'a [RefLabel],
    graph_width: f32,
    is_head: bool,
}

impl CommitRow<'_> {
    fn paint(&self, ui: &mut Ui, selected: bool) -> egui::Response {
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::click());
        let visuals = ui.visuals().clone();
        if selected {
            ui.painter().rect_filled(rect, 0.0, visuals.selection.bg_fill);
        } else if response.hovered() {
            ui.painter().rect_filled(rect, 0.0, visuals.widgets.hovered.weak_bg_fill);
        }

        if let Some(graph_row) = self.graph_row {
            paint_graph(ui, graph_row, rect, self.is_head);
        }

        let font = FontId::proportional(13.0);
        let mut x = rect.left() + self.graph_width + 4.0;
        let meta_left = (rect.right() - META_WIDTH).max(x + 120.0);
        for label in self.labels {
            x = paint_ref_label(ui, label, pos2(x, rect.center().y)) + 4.0;
        }

        let text_color = if selected { visuals.selection.stroke.color } else { visuals.text_color() };
        let summary_clip = Rect::from_min_max(pos2(x, rect.top()), pos2(meta_left - 8.0, rect.bottom()));
        ui.painter().with_clip_rect(summary_clip.intersect(ui.clip_rect())).text(
            pos2(x, rect.center().y),
            Align2::LEFT_CENTER,
            &self.commit.summary,
            font.clone(),
            text_color,
        );

        let weak = visuals.weak_text_color();
        let meta_clip = Rect::from_min_max(pos2(meta_left, rect.top()), rect.max);
        let meta_painter = ui.painter().with_clip_rect(meta_clip.intersect(ui.clip_rect()));
        meta_painter.text(pos2(meta_left, rect.center().y), Align2::LEFT_CENTER, &self.commit.author_name, font.clone(), weak);
        meta_painter.text(
            pos2(rect.right() - 70.0, rect.center().y),
            Align2::LEFT_CENTER,
            &self.commit.short_id,
            theme::mono(12.0),
            weak,
        );
        meta_painter.text(
            pos2(rect.right() - 76.0, rect.center().y),
            Align2::RIGHT_CENTER,
            theme::relative_time(self.commit.time),
            FontId::proportional(12.0),
            weak,
        );

        response.on_hover_text(format!(
            "{}\n\n{} <{}>\n{}",
            self.commit.message.trim(),
            self.commit.author_name,
            self.commit.author_email,
            theme::full_date(self.commit.time)
        ))
    }
}

fn lane_x(rect: Rect, lane: usize) -> f32 {
    rect.left() + 8.0 + lane as f32 * LANE_WIDTH
}

fn paint_graph(ui: &Ui, row: &GraphRow, rect: Rect, is_head: bool) {
    let painter = ui.painter();
    let (top, mid, bottom) = (rect.top(), rect.center().y, rect.bottom());
    for edge in &row.upper {
        let stroke = Stroke::new(1.6, theme::lane_color(edge.color_lane));
        painter.line_segment([pos2(lane_x(rect, edge.from), top), pos2(lane_x(rect, edge.to), mid)], stroke);
    }
    for edge in &row.lower {
        let stroke = Stroke::new(1.6, theme::lane_color(edge.color_lane));
        painter.line_segment([pos2(lane_x(rect, edge.from), mid), pos2(lane_x(rect, edge.to), bottom)], stroke);
    }
    let center = pos2(lane_x(rect, row.column), mid);
    let color = theme::lane_color(row.column);
    if is_head {
        painter.circle_filled(center, 5.0, ui.visuals().panel_fill);
        painter.circle_stroke(center, 5.0, Stroke::new(2.0, color));
    } else {
        painter.circle_filled(center, 4.0, color);
    }
}

/// Paints a coloured pill with the ref name; returns its right edge.
fn paint_ref_label(ui: &Ui, label: &RefLabel, left_center: Pos2) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(label.name.clone(), FontId::proportional(11.5), Color32::WHITE);
    let size = galley.size() + vec2(10.0, 4.0);
    let rect = Rect::from_min_size(pos2(left_center.x, left_center.y - size.y / 2.0), size);
    ui.painter().rect_filled(rect, CornerRadius::same(4), theme::ref_label_color(label.kind));
    ui.painter().galley(rect.min + vec2(5.0, 2.0), galley, Color32::WHITE);
    rect.right()
}

fn commit_menu(ui: &mut Ui, commit: &CommitInfo, state: &RepoState, actions: &mut Vec<Action>) {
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
