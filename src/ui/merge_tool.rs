//! Three-pane merge tool for a conflicted file: the current branch's version
//! (A) and the incoming version (B) side by side, with a checkbox on each
//! conflict to choose what goes into the Output below. The output can also
//! be edited by hand before saving.

use egui::{
    Align2, Color32, FontId, Key, Modifiers, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, pos2, vec2,
};

use crate::actions::Action;
use crate::git::conflicts::Segment;
use crate::state::{MergeSession, Origin, RepoState};
use crate::ui::file_tree::paint_checkbox;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;

const ROW_HEIGHT: f32 = 19.0;
const GUTTER: f32 = 22.0;
const LINE_NO_WIDTH: f32 = 44.0;
const OURS_COLOR: Color32 = Color32::from_rgb(21, 160, 191);
const THEIRS_COLOR: Color32 = Color32::from_rgb(230, 180, 40);
const UNRESOLVED_COLOR: Color32 = Color32::from_rgb(200, 60, 170);

/// One aligned row of the A/B panes.
struct PaneRow<'a> {
    ours: Option<(usize, &'a str)>,
    theirs: Option<(usize, &'a str)>,
    conflict: Option<usize>,
    /// First row of its conflict: shows the checkboxes.
    starts_conflict: bool,
}

pub fn show(ui: &mut Ui, state: &mut RepoState, allow_keyboard: bool, actions: &mut Vec<Action>) {
    let Some(session) = state.merge.as_mut() else { return };
    if allow_keyboard {
        handle_keyboard(ui, session, actions);
    }
    let mut reload = false;
    header(ui, session, &mut reload, actions);
    ui.separator();

    let available = ui.available_height();
    egui::Panel::bottom("merge-output")
        .resizable(true)
        .default_size(available * 0.42)
        .size_range(120.0..=(available - 120.0).max(121.0))
        .show(ui, |ui| output_panel(ui, session));
    egui::CentralPanel::default().show(ui, |ui| side_panes(ui, session));
    session.scroll_to_current = false;

    if reload {
        state.merge = None;
        state.reload_working_diff();
    }
}

fn handle_keyboard(ui: &Ui, session: &mut MergeSession, actions: &mut Vec<Action>) {
    if ui.ctx().egui_wants_keyboard_input() {
        return;
    }
    ui.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::N) {
            session.step(true);
        } else if i.consume_key(Modifiers::NONE, Key::P) {
            session.step(false);
        } else if i.consume_key(Modifiers::NONE, Key::Num1) {
            session.toggle(session.current, true);
        } else if i.consume_key(Modifiers::NONE, Key::Num2) {
            session.toggle(session.current, false);
        } else if session.is_complete() && i.consume_key(Modifiers::COMMAND, Key::S) {
            actions.push(Action::SaveMergeResolution);
        }
    });
}

fn header(ui: &mut Ui, session: &mut MergeSession, reload: &mut bool, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        icons::inline(ui, Icon::Warning, 16.0, ui.visuals().warn_fg_color);
        ui.label(RichText::new(&session.path).strong());
        let unresolved = session.unresolved_count();
        let summary = match (session.edited.is_some(), unresolved) {
            (true, _) => "output edited by hand".to_owned(),
            (false, 0) => format!("{} conflicts · all resolved", session.conflict_count()),
            (false, n) => format!("{} conflicts · {n} unresolved", session.conflict_count()),
        };
        ui.weak(summary);

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let save = egui::Button::new(RichText::new("Save & mark resolved").strong());
            let hint = if session.is_complete() {
                format!("Write the output to the file and stage it ({})", theme::cmd_shortcut("S"))
            } else {
                "Choose A, B or both for every conflict first, or edit the output".to_owned()
            };
            if ui.add_enabled(session.is_complete(), save).on_hover_text(hint).clicked() {
                actions.push(Action::SaveMergeResolution);
            }
            if ui.button("Take all B").on_hover_text("Use the incoming version for every conflict").clicked() {
                session.take_all(false);
            }
            if ui.button("Take all A").on_hover_text("Use the current version for every conflict").clicked() {
                session.take_all(true);
            }
            if ui.button("Reload").on_hover_text("Re-read the file and clear all choices").clicked() {
                *reload = true;
            }
        });
    });
}

// ----------------------------------------------------------------------------
// A / B panes

fn side_panes(ui: &mut Ui, session: &mut MergeSession) {
    let rows = aligned_rows(session);
    let width = ui.available_width();
    let half = (width / 2.0).floor();

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        pane_title(ui, half, "A", "Current", &session.file.ours_label, OURS_COLOR);
        pane_title(ui, width - half, "B", "Incoming", &session.file.theirs_label, THEIRS_COLOR);
    });

    let mut scroll = ScrollArea::vertical().id_salt(("merge-panes", &session.path)).auto_shrink(false);
    if session.scroll_to_current
        && let Some(row) = rows.iter().position(|r| r.starts_conflict && r.conflict == Some(session.current))
    {
        scroll = scroll.vertical_scroll_offset((row as f32 * ROW_HEIGHT - 60.0).max(0.0));
    }

    let mut toggles: Vec<(usize, bool)> = Vec::new();
    let mut focus: Option<usize> = None;
    scroll.show_rows(ui, ROW_HEIGHT, rows.len(), |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for row in &rows[range] {
            let (rect, response) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::click());
            let left = Rect::from_min_max(rect.min, pos2(rect.left() + half, rect.bottom()));
            let right = Rect::from_min_max(pos2(left.right(), rect.top()), rect.max);
            let ours = PaneSide { rect: left, line: row.ours, ours: true };
            let theirs = PaneSide { rect: right, line: row.theirs, ours: false };
            for side in [ours, theirs] {
                if let Some(toggled) = side.paint(ui, row, session) {
                    toggles.push((toggled, side.ours));
                }
            }
            ui.painter().line_segment(
                [pos2(left.right(), rect.top()), pos2(left.right(), rect.bottom())],
                ui.visuals().widgets.noninteractive.bg_stroke,
            );
            if response.clicked() && row.conflict.is_some() {
                focus = row.conflict;
            }
        }
    });
    for (conflict, ours) in toggles {
        session.toggle(conflict, ours);
    }
    if let Some(conflict) = focus {
        session.current = conflict;
    }
}

fn pane_title(ui: &mut Ui, width: f32, badge: &str, role: &str, label: &str, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
    let badge_rect = Rect::from_min_size(pos2(rect.left() + 8.0, rect.center().y - 9.0), vec2(18.0, 18.0));
    painter.rect_stroke(badge_rect, 3.0, Stroke::new(1.5, color), egui::StrokeKind::Inside);
    painter.text(badge_rect.center(), Align2::CENTER_CENTER, badge, FontId::proportional(12.0), color);
    let text = if label.is_empty() { role.to_owned() } else { format!("{role} · {label}") };
    painter.text(pos2(badge_rect.right() + 8.0, rect.center().y), Align2::LEFT_CENTER, text, FontId::proportional(13.0), ui.visuals().text_color());
}

struct PaneSide<'a> {
    rect: Rect,
    line: Option<(usize, &'a str)>,
    ours: bool,
}

impl PaneSide<'_> {
    /// Paints one half of a row; returns the conflict whose checkbox was clicked.
    fn paint(&self, ui: &Ui, row: &PaneRow<'_>, session: &MergeSession) -> Option<usize> {
        let painter = ui.painter_at(self.rect);
        let color = if self.ours { OURS_COLOR } else { THEIRS_COLOR };
        let mut clicked = None;
        if let Some(conflict) = row.conflict {
            let choice = session.choices[conflict];
            let taken = if self.ours { choice.ours } else { choice.theirs };
            let strength = if taken { 0.30 } else { 0.10 };
            painter.rect_filled(self.rect, 0.0, color.gamma_multiply(strength));
            let bar_width = if conflict == session.current { 4.0 } else { 2.0 };
            let bar = Rect::from_min_size(pos2(self.rect.left() + GUTTER, self.rect.top()), vec2(bar_width, self.rect.height()));
            painter.rect_filled(bar, 0.0, color);
            if row.starts_conflict {
                let box_rect = Rect::from_center_size(pos2(self.rect.left() + GUTTER / 2.0, self.rect.center().y), vec2(13.0, 13.0));
                let id = ui.scope_id().with(("merge-check", conflict, self.ours));
                let response = ui.interact(box_rect, id, Sense::click());
                paint_checkbox(ui, box_rect, taken, response.hovered());
                let side = if self.ours { "A (current)" } else { "B (incoming)" };
                if response.on_hover_text(format!("Take {side} for this conflict ({})", if self.ours { 1 } else { 2 })).clicked() {
                    clicked = Some(conflict);
                }
            }
        }
        if let Some((number, text)) = self.line {
            let y = self.rect.center().y;
            let weak = theme::diff_colors(ui.visuals()).gutter_text;
            let number_right = self.rect.left() + GUTTER + LINE_NO_WIDTH;
            painter.text(pos2(number_right, y), Align2::RIGHT_CENTER, number.to_string(), theme::mono(11.5), weak);
            painter.text(pos2(number_right + 12.0, y), Align2::LEFT_CENTER, text.replace('\t', "    "), theme::mono(12.5), ui.visuals().text_color());
        }
        clicked
    }
}

/// Lines of both sides, padded so each conflict lines up across the panes.
fn aligned_rows(session: &MergeSession) -> Vec<PaneRow<'_>> {
    let mut rows = Vec::new();
    let (mut ours_no, mut theirs_no) = (1, 1);
    let mut conflict = 0;
    for segment in &session.file.segments {
        match segment {
            Segment::Common(lines) => {
                for line in lines {
                    rows.push(PaneRow {
                        ours: Some((ours_no, line)),
                        theirs: Some((theirs_no, line)),
                        conflict: None,
                        starts_conflict: false,
                    });
                    ours_no += 1;
                    theirs_no += 1;
                }
            }
            Segment::Conflict(block) => {
                let height = block.ours.len().max(block.theirs.len()).max(1);
                for k in 0..height {
                    let ours = block.ours.get(k).map(|l| (ours_no + k, l.as_str()));
                    let theirs = block.theirs.get(k).map(|l| (theirs_no + k, l.as_str()));
                    rows.push(PaneRow { ours, theirs, conflict: Some(conflict), starts_conflict: k == 0 });
                }
                ours_no += block.ours.len();
                theirs_no += block.theirs.len();
                conflict += 1;
            }
        }
    }
    rows
}

// ----------------------------------------------------------------------------
// Output

fn output_panel(ui: &mut Ui, session: &mut MergeSession) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Output").strong().size(15.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if session.edited.is_some() {
                if ui.button("Discard edits").on_hover_text("Go back to the A/B choices").clicked() {
                    session.discard_edits();
                }
            } else if ui.button("Edit").on_hover_text("Edit the output by hand").clicked() {
                session.begin_editing();
            }
            ui.separator();
            if icons::small_icon_button(ui, Icon::ChevronDown).on_hover_text("Next conflict (n)").clicked() {
                session.step(true);
            }
            if icons::small_icon_button(ui, Icon::ChevronUp).on_hover_text("Previous conflict (p)").clicked() {
                session.step(false);
            }
            let position = format!("conflict {} of {}", session.current + 1, session.conflict_count());
            ui.label(RichText::new(position).color(OURS_COLOR));
        });
    });
    ui.separator();

    if let Some(edited) = session.edited.as_mut() {
        ScrollArea::vertical().id_salt("merge-output-edit").auto_shrink(false).show(ui, |ui| {
            ui.add(TextEdit::multiline(edited).code_editor().desired_width(f32::INFINITY).desired_rows(20));
        });
        return;
    }

    let lines = session.output_lines();
    let mut scroll = ScrollArea::vertical().id_salt(("merge-output", &session.path)).auto_shrink(false);
    if session.scroll_to_current
        && let Some(row) = lines.iter().position(|(_, origin)| conflict_of(*origin) == Some(session.current))
    {
        scroll = scroll.vertical_scroll_offset((row as f32 * ROW_HEIGHT - 40.0).max(0.0));
    }
    let width = ui.available_width();
    scroll.show_rows(ui, ROW_HEIGHT, lines.len(), |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for index in range {
            let (text, origin) = &lines[index];
            let (rect, _) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::hover());
            let painter = ui.painter_at(rect);
            let color = match origin {
                Origin::Common => None,
                Origin::Ours(_) => Some(OURS_COLOR),
                Origin::Theirs(_) => Some(THEIRS_COLOR),
                Origin::Unresolved(_) => Some(UNRESOLVED_COLOR),
            };
            if let Some(color) = color {
                painter.rect_filled(rect, 0.0, color.gamma_multiply(0.18));
                painter.rect_filled(Rect::from_min_size(pos2(rect.left() + GUTTER, rect.top()), vec2(3.0, rect.height())), 0.0, color);
            }
            let number_right = rect.left() + GUTTER + LINE_NO_WIDTH;
            let weak = theme::diff_colors(ui.visuals()).gutter_text;
            painter.text(pos2(number_right, rect.center().y), Align2::RIGHT_CENTER, (index + 1).to_string(), theme::mono(11.5), weak);
            painter.text(pos2(number_right + 12.0, rect.center().y), Align2::LEFT_CENTER, text.replace('\t', "    "), theme::mono(12.5), ui.visuals().text_color());
        }
    });
}

fn conflict_of(origin: Origin) -> Option<usize> {
    match origin {
        Origin::Common => None,
        Origin::Ours(i) | Origin::Theirs(i) | Origin::Unresolved(i) => Some(i),
    }
}
