//! The "Review" view: compares two branches the way a pull request does.
//! Changed files are shown as a folder tree that can be ticked off as
//! viewed, next to the diff of the selected file.

use egui::{Key, Modifiers, RichText, ScrollArea, Ui};

use crate::actions::{Action, View};
use crate::git::{CommitInfo, FileDiff};
use crate::settings::DiffMode;
use crate::state::RepoState;
use crate::ui::diff_view::{self, HunkControls};
use crate::ui::file_tree::FileTree;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum SideTab {
    #[default]
    Files,
    Commits,
}

pub fn show(ui: &mut Ui, state: &mut RepoState, diff_mode: DiffMode, allow_keyboard: bool, actions: &mut Vec<Action>) {
    let current = state.head.branch.clone();
    state.review.ensure_defaults(&state.repo, current.as_deref());
    if allow_keyboard {
        handle_keyboard(ui, state);
    }

    toolbar(ui, state, actions);
    ui.separator();

    if let Some(error) = &state.review.error {
        ui.centered_and_justified(|ui| ui.colored_label(ui.visuals().error_fg_color, error));
        return;
    }
    if state.review.file_count() == 0 {
        let note = format!("'{}' has no changes compared with '{}'", state.review.head, state.review.base);
        ui.centered_and_justified(|ui| ui.weak(note));
        return;
    }

    egui::Panel::left("review-files")
        .resizable(true)
        .default_size(320.0)
        .size_range(220.0..=560.0)
        .show(ui, |ui| side_panel(ui, state, actions));
    egui::CentralPanel::default().show(ui, |ui| file_diff(ui, state, diff_mode, actions));
}

fn handle_keyboard(ui: &Ui, state: &mut RepoState) {
    if ui.ctx().egui_wants_keyboard_input() {
        return;
    }
    let count = state.review.file_count();
    if count == 0 {
        return;
    }
    let review = &mut state.review;
    ui.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::J) || i.consume_key(Modifiers::NONE, Key::ArrowDown) {
            review.selected_file = (review.selected_file + 1).min(count - 1);
        } else if i.consume_key(Modifiers::NONE, Key::K) || i.consume_key(Modifiers::NONE, Key::ArrowUp) {
            review.selected_file = review.selected_file.saturating_sub(1);
        } else if i.consume_key(Modifiers::NONE, Key::V) {
            mark_selected_viewed_and_advance(review);
        }
    });
}

/// Ticks the selected file as viewed and moves to the next one not viewed yet.
fn mark_selected_viewed_and_advance(review: &mut crate::state::ReviewState) {
    let Some(path) = review.comparison.as_ref().and_then(|c| c.files.get(review.selected_file)).map(|f| f.path.clone())
    else {
        return;
    };
    let was_viewed = review.viewed.contains(&path);
    review.toggle_viewed(&path);
    if !was_viewed && let Some(next) = review.next_unviewed() {
        review.selected_file = next;
    }
}

fn toolbar(ui: &mut Ui, state: &RepoState, actions: &mut Vec<Action>) {
    let review = &state.review;
    ui.horizontal(|ui| {
        icons::inline(ui, Icon::Review, 16.0, ui.visuals().weak_text_color());
        ui.label(RichText::new("Compare").strong());
        let mut base = review.base.clone();
        let mut head = review.head.clone();
        branch_picker(ui, "review-base", &mut base, state);
        icons::inline(ui, Icon::ChevronRight, 12.0, ui.visuals().weak_text_color()).on_hover_text("changes from the right branch, merged into the left");
        branch_picker(ui, "review-head", &mut head, state);
        if icons::icon_button(ui, Icon::Swap).on_hover_text("Swap branches").clicked() {
            std::mem::swap(&mut base, &mut head);
        }
        if base != review.base || head != review.head {
            actions.push(Action::Compare { base, head });
        }
        if icons::icon_button(ui, Icon::Refresh).on_hover_text("Compare again").clicked() {
            actions.push(Action::Compare { base: review.base.clone(), head: review.head.clone() });
        }

        let Some(comparison) = &review.comparison else { return };
        ui.separator();
        let added: usize = comparison.files.iter().map(|f| f.additions).sum();
        let removed: usize = comparison.files.iter().map(|f| f.deletions).sum();
        let colors = theme::diff_colors(ui.visuals());
        ui.label(format!("{} files", comparison.files.len()));
        ui.label(RichText::new(format!("+{added}")).color(colors.added_text).monospace());
        ui.label(RichText::new(format!("−{removed}")).color(colors.removed_text).monospace());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let viewed = comparison.files.iter().filter(|f| review.viewed.contains(&f.path)).count();
            let total = comparison.files.len();
            ui.add(
                egui::ProgressBar::new(viewed as f32 / total.max(1) as f32)
                    .desired_width(120.0)
                    .text(format!("{viewed}/{total} viewed")),
            )
            .on_hover_text("Press v to mark the file viewed and jump to the next one");
        });
    });
}

fn branch_picker(ui: &mut Ui, id: &str, value: &mut String, state: &RepoState) {
    egui::ComboBox::from_id_salt(id).selected_text(value.as_str()).width(190.0).height(420.0).show_ui(ui, |ui| {
        ui.weak("Local");
        for branch in state.local_branches() {
            ui.selectable_value(value, branch.name.clone(), &branch.name);
        }
        ui.separator();
        ui.weak("Remote");
        for branch in state.remote_branches() {
            ui.selectable_value(value, branch.name.clone(), &branch.name);
        }
    });
}

fn side_panel(ui: &mut Ui, state: &mut RepoState, actions: &mut Vec<Action>) {
    let tab_id = ui.scope_id().with("review-tab");
    let mut tab: SideTab = ui.data(|d| d.get_temp(tab_id)).unwrap_or_default();
    let Some(comparison) = &state.review.comparison else { return };
    ui.horizontal(|ui| {
        ui.selectable_value(&mut tab, SideTab::Files, format!("Files ({})", comparison.files.len()));
        ui.selectable_value(&mut tab, SideTab::Commits, format!("Commits ({})", comparison.commits.len()));
    });
    ui.data_mut(|d| d.insert_temp(tab_id, tab));
    ui.separator();

    match tab {
        SideTab::Files => {
            let tree = ScrollArea::vertical().id_salt("review-tree").auto_shrink(false).show(ui, |ui| {
                FileTree::new("review", &comparison.files)
                    .selected(state.review.selected_file)
                    .viewed(&state.review.viewed)
                    .show(ui, &mut |ui, file: &FileDiff| file_menu(ui, file, actions))
            });
            if let Some(index) = tree.inner.clicked {
                state.review.selected_file = index;
            }
            if let Some(index) = tree.inner.toggled_viewed {
                let path = comparison.files[index].path.clone();
                state.review.toggle_viewed(&path);
            }
        }
        SideTab::Commits => {
            ScrollArea::vertical().id_salt("review-commits").auto_shrink(false).show(ui, |ui| {
                for commit in &comparison.commits {
                    commit_row(ui, commit, actions);
                }
            });
        }
    }
}

fn file_menu(ui: &mut Ui, file: &FileDiff, actions: &mut Vec<Action>) {
    if ui.button("Copy path").clicked() {
        actions.push(Action::CopyText(file.path.clone()));
        ui.close();
    }
    if ui.button("Open file").clicked() {
        actions.push(Action::OpenFile(file.path.clone()));
        ui.close();
    }
}

fn commit_row(ui: &mut Ui, commit: &CommitInfo, actions: &mut Vec<Action>) {
    let response = ui
        .add(egui::Button::selectable(false, format!("{}  {}", commit.short_id, commit.summary)).truncate())
        .on_hover_text(format!("{}\n{} · {}\nClick to open in the commit graph", commit.summary, commit.author_name, theme::relative_time(commit.time)));
    if response.clicked() {
        actions.push(Action::SetView(View::History));
        actions.push(Action::SelectCommit(commit.id));
    }
}

fn file_diff(ui: &mut Ui, state: &mut RepoState, diff_mode: DiffMode, actions: &mut Vec<Action>) {
    let review = &mut state.review;
    let Some(comparison) = &review.comparison else { return };
    let count = comparison.files.len();
    let Some(file) = comparison.files.get(review.selected_file) else { return };
    let viewed = review.viewed.contains(&file.path);

    let mut toggle = false;
    let mut step: i32 = 0;
    ui.horizontal(|ui| {
        if icons::small_icon_button(ui, Icon::ChevronUp).on_hover_text("Previous file (k)").clicked() {
            step = -1;
        }
        if icons::small_icon_button(ui, Icon::ChevronDown).on_hover_text("Next file (j)").clicked() {
            step = 1;
        }
        ui.weak(format!("File {} of {count}", review.selected_file + 1));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut checked = viewed;
            if ui.checkbox(&mut checked, "Mark as viewed").on_hover_text("v").changed() {
                toggle = true;
            }
        });
    });
    diff_view::show(ui, file, diff_mode, HunkControls::None, actions);

    if toggle {
        mark_selected_viewed_and_advance(review);
    }
    if step != 0 {
        review.selected_file = (review.selected_file as i32 + step).clamp(0, count as i32 - 1) as usize;
    }
}
