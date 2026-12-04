//! Toolbar indicator for predicted merge conflicts, with a popover that
//! explains which branches clash and offers ways to deal with it early.

use egui::{Align2, Color32, CornerRadius, FontId, Frame, Margin, Popup, PopupCloseBehavior, RichText, Sense, Shape, Stroke, Ui, pos2, vec2};

use crate::actions::Action;
use crate::git::conflict_check::ConflictPrediction;
use crate::state::RepoState;
use crate::ui::icons::{self, Icon};

const WARNING: Color32 = Color32::from_rgb(240, 160, 40);
const BRANCH_COLOR: Color32 = Color32::from_rgb(21, 130, 150);
const TARGET_COLOR: Color32 = Color32::from_rgb(40, 90, 180);
const MAX_FILES_LISTED: usize = 8;

pub fn show(ui: &mut Ui, state: &RepoState, actions: &mut Vec<Action>) {
    let check = &state.conflict_check;
    if check.is_running() && check.predictions().is_empty() {
        ui.spinner().on_hover_text("Checking for conflicts with the target branch…");
        return;
    }
    let Some(first) = check.predictions().first() else { return };

    let response = alert_button(ui, first);
    Popup::from_toggle_button_response(&response)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .frame(Frame::popup(ui.style()).inner_margin(Margin::same(16)))
        .width(440.0)
        .show(|ui| {
            for (index, prediction) in check.predictions().iter().enumerate() {
                if index > 0 {
                    ui.separator();
                }
                prediction_card(ui, prediction, actions);
            }
            ui.separator();
            ui.label(RichText::new("OTHER OPTIONS").small().weak());
            if action_row(ui, Icon::EyeOff, &[("Stop detecting conflicts", None)]) {
                actions.push(Action::SetConflictDetection(false));
                ui.close();
            }
        });
}

fn alert_button(ui: &mut Ui, prediction: &ConflictPrediction) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 6.0, WARNING.gamma_multiply(0.2));
    }
    icons::paint(ui.painter(), rect.shrink(7.0), Icon::Warning, WARNING);
    response.on_hover_text(format!(
        "{} conflicting file(s) with {} — click for details",
        prediction.files.len(),
        prediction.target
    ))
}

fn prediction_card(ui: &mut Ui, prediction: &ConflictPrediction, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        icons::inline(ui, Icon::Warning, 20.0, WARNING);
        ui.label(RichText::new("Conflict detected with target branch").size(17.0).strong());
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        illustration(ui);
        ui.vertical(|ui| {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label("Your branch:");
                pill(ui, &prediction.branch, BRANCH_COLOR);
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Merge target:");
                pill(ui, &prediction.target, TARGET_COLOR);
            });
        });
    });
    ui.add_space(6.0);
    egui::CollapsingHeader::new(format!("{} conflicting file(s)", prediction.files.len()))
        .id_salt(("predicted-files", &prediction.target))
        .show(ui, |ui| {
            for file in prediction.files.iter().take(MAX_FILES_LISTED) {
                ui.monospace(file);
            }
            if prediction.files.len() > MAX_FILES_LISTED {
                ui.weak(format!("and {} more", prediction.files.len() - MAX_FILES_LISTED));
            }
        });

    ui.add_space(6.0);
    ui.label(RichText::new("VIEW AND RESOLVE").small().weak());
    let (branch, target) = (prediction.branch.as_str(), prediction.target.as_str());
    if action_row(ui, Icon::Rebase, &[("Rebase", None), (branch, Some(BRANCH_COLOR)), ("onto", None), (target, Some(TARGET_COLOR))]) {
        actions.push(Action::RebaseOnto(target.to_owned()));
        ui.close();
    }
    if action_row(ui, Icon::Merge, &[("Merge", None), (target, Some(TARGET_COLOR)), ("into", None), (branch, Some(BRANCH_COLOR))]) {
        actions.push(Action::MergeBranch(target.to_owned()));
        ui.close();
    }
    if action_row(ui, Icon::Review, &[("Review", None), (branch, Some(BRANCH_COLOR)), ("against", None), (target, Some(TARGET_COLOR))]) {
        actions.push(Action::Compare { base: target.to_owned(), head: branch.to_owned() });
        ui.close();
    }
}

/// Two lanes, with the target's change arriving at your branch's tip.
fn illustration(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(84.0, 96.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 10.0, ui.visuals().extreme_bg_color);
    let mine = pos2(rect.left() + 26.0, rect.top() + 18.0);
    let target = pos2(rect.left() + 58.0, rect.top() + 58.0);
    let stroke = Stroke::new(2.5, BRANCH_COLOR);
    painter.line_segment([mine, pos2(mine.x, rect.bottom() - 30.0)], stroke);
    painter.add(Shape::line(
        vec![pos2(mine.x, rect.bottom() - 30.0), pos2(mine.x + 8.0, rect.bottom() - 18.0), pos2(target.x, rect.bottom() - 12.0)],
        stroke,
    ));
    painter.line_segment([target, pos2(target.x, rect.bottom() - 10.0)], Stroke::new(2.5, TARGET_COLOR));
    painter.add(Shape::dashed_line(&[mine, pos2(target.x - 2.0, mine.y + 10.0), pos2(target.x, target.y - 10.0)], Stroke::new(2.0, WARNING), 4.0, 3.0));
    painter.circle_filled(mine, 6.0, BRANCH_COLOR);
    painter.circle_stroke(target, 7.0, Stroke::new(2.0, WARNING));
    painter.circle_filled(target, 3.0, WARNING);
}

fn pill(ui: &mut Ui, text: &str, color: Color32) {
    Frame::new()
        .fill(color.gamma_multiply(0.85))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| ui.label(RichText::new(text).color(Color32::WHITE)));
}

/// A clickable row made of plain words and coloured branch pills.
fn action_row(ui: &mut Ui, icon: Icon, parts: &[(&str, Option<Color32>)]) -> bool {
    let response = ui
        .scope(|ui| {
            ui.horizontal(|ui| {
                icons::inline(ui, icon, 16.0, ui.visuals().text_color());
                for (text, color) in parts {
                    match color {
                        Some(color) => pill(ui, text, *color),
                        None => {
                            ui.label(*text);
                        }
                    }
                }
            })
            .response
        })
        .inner;
    let response = ui.interact(response.rect, response.id.with("action-row"), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(response.rect.expand(3.0), 4.0, ui.visuals().widgets.hovered.weak_bg_fill.gamma_multiply(0.5));
        ui.painter().text(
            response.rect.right_center() + vec2(-2.0, 0.0),
            Align2::RIGHT_CENTER,
            "›",
            FontId::proportional(16.0),
            ui.visuals().weak_text_color(),
        );
    }
    response.clicked()
}
