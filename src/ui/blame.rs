//! Window showing who last changed each line of a file.

use egui::{Align2, Color32, Rect, RichText, ScrollArea, Sense, pos2, vec2};

use crate::actions::{Action, View};
use crate::git::short_oid;
use crate::state::BlameView;
use crate::ui::theme;

const ROW_HEIGHT: f32 = 18.0;
const META_WIDTH: f32 = 300.0;

/// Draws the blame window; returns `false` once the user closes it.
pub fn show(ctx: &egui::Context, blame: &BlameView, actions: &mut Vec<Action>) -> bool {
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        return false;
    }
    let mut open = true;
    egui::Window::new(RichText::new(format!("Blame — {}", blame.path)).strong())
        .id(egui::Id::unique("blame-window"))
        .open(&mut open)
        .default_size([960.0, 620.0])
        .resizable(true)
        .show(ctx, |ui| {
            ui.weak("Click a commit to open it in History.");
            ScrollArea::both()
                .auto_shrink(false)
                .show_rows(ui, ROW_HEIGHT, blame.lines.len(), |ui, range| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let font = theme::mono(12.0);
                    let weak = ui.visuals().weak_text_color();
                    let text_color = ui.visuals().text_color();
                    for i in range {
                        let line = &blame.lines[i];
                        let starts_block = i == 0 || blame.lines[i - 1].commit != line.commit;
                        let (rect, response) =
                            ui.allocate_exact_size(vec2(ui.available_width().max(1200.0), ROW_HEIGHT), Sense::click());
                        let meta = Rect::from_min_size(rect.min, vec2(META_WIDTH, ROW_HEIGHT));
                        let shade = if lane_parity(line.commit) { Color32::from_black_alpha(18) } else { Color32::TRANSPARENT };
                        ui.painter().rect_filled(meta, 0.0, shade);

                        if starts_block {
                            let summary = format!(
                                "{}  {}  {}",
                                short_oid(line.commit),
                                theme::short_date(line.time),
                                line.author
                            );
                            ui.painter().with_clip_rect(meta).text(
                                pos2(meta.left() + 4.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                summary,
                                font.clone(),
                                weak,
                            );
                        }
                        ui.painter().text(
                            pos2(meta.right() + 44.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            line.line_no.to_string(),
                            font.clone(),
                            weak,
                        );
                        ui.painter().text(
                            pos2(meta.right() + 54.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            &line.content,
                            font.clone(),
                            text_color,
                        );
                        if response.clicked() && !line.commit.is_zero() {
                            actions.push(Action::SetView(View::History));
                            actions.push(Action::SelectCommit(line.commit));
                        }
                    }
                });
        });
    open
}

/// Alternates the background per commit so blocks are easy to tell apart.
fn lane_parity(id: git2::Oid) -> bool {
    id.as_bytes()[0].is_multiple_of(2)
}
