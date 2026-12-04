//! Narrow icon bar on the far left for switching views, with badges for
//! pending changes and conflicts, plus quick access to the command palette.

use egui::{Align2, Color32, FontId, Rect, Sense, Ui, pos2, vec2};

use crate::actions::{Action, View};
use crate::state::RepoState;
use crate::ui::dialogs::Dialog;
use crate::ui::icons::{self, Icon};
use crate::ui::theme;

pub const WIDTH: f32 = 52.0;
const ITEM_SIZE: f32 = 44.0;

pub fn show(ui: &mut Ui, state: &RepoState, current: View, actions: &mut Vec<Action>) {
    ui.add_space(6.0);
    for view in View::ALL {
        let badge = badge_for(view, state);
        let tip = format!("{} ({})", view.title(), theme::cmd_shortcut(view.shortcut_digit()));
        if item(ui, view_icon(view), view == current, badge).on_hover_text(tip).clicked() {
            actions.push(Action::SetView(view));
        }
    }

    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
        ui.add_space(6.0);
        if item(ui, Icon::Keyboard, false, None).on_hover_text("Keyboard shortcuts (?)").clicked() {
            actions.push(Action::ShowDialog(Dialog::Shortcuts));
        }
        if item(ui, Icon::Terminal, false, None).on_hover_text("Open in terminal").clicked() {
            actions.push(Action::OpenTerminal);
        }
        if item(ui, Icon::Command, false, None)
            .on_hover_text(format!("Command palette ({})", theme::cmd_shortcut("K")))
            .clicked()
        {
            actions.push(Action::OpenCommandPalette);
        }
    });
}

fn view_icon(view: View) -> Icon {
    match view {
        View::Changes => Icon::Changes,
        View::History => Icon::Graph,
        View::Review => Icon::Review,
        View::Map => Icon::Map,
    }
}

/// A count and its colour, shown in the corner of the icon.
fn badge_for(view: View, state: &RepoState) -> Option<(String, Color32)> {
    match view {
        View::Changes => {
            let conflicts = state.status.conflicted.len();
            let changes = conflicts + state.status.unstaged.len() + state.status.staged.len();
            if conflicts > 0 {
                Some((conflicts.to_string(), Color32::from_rgb(230, 120, 40)))
            } else {
                (changes > 0).then(|| (changes.to_string(), Color32::from_rgb(56, 132, 247)))
            }
        }
        _ => None,
    }
}

fn item(ui: &mut Ui, icon: Icon, selected: bool, badge: Option<(String, Color32)>) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(WIDTH, ITEM_SIZE), Sense::click());
    let visuals = ui.visuals();
    let painter = ui.painter();
    if selected {
        painter.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height())), 1.0, visuals.selection.stroke.color);
    }
    let tile = Rect::from_center_size(rect.center(), vec2(36.0, 36.0));
    if selected {
        painter.rect_filled(tile, 8.0, visuals.selection.bg_fill.gamma_multiply(0.6));
    } else if response.hovered() {
        painter.rect_filled(tile, 8.0, visuals.widgets.hovered.weak_bg_fill);
    }
    let color = if selected || response.hovered() { visuals.strong_text_color() } else { visuals.weak_text_color() };
    icons::paint(painter, Rect::from_center_size(rect.center(), vec2(20.0, 20.0)), icon, color);

    if let Some((text, fill)) = badge {
        let text = if text.len() > 3 { "99+".to_owned() } else { text };
        let width = 8.0 + text.len() as f32 * 6.0;
        let badge = Rect::from_center_size(pos2(tile.right() - 4.0, tile.top() + 5.0), vec2(width.max(16.0), 15.0));
        painter.rect_filled(badge, 7.5, fill);
        painter.text(badge.center(), Align2::CENTER_CENTER, text, FontId::proportional(10.0), Color32::WHITE);
    }
    response
}
