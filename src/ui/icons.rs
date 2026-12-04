//! Crisp vector-painted icons and icon+label button helpers.
//!
//! Drawing icons with [`egui::Painter`] avoids missing-glyph boxes across fonts
//! and keeps strokes sharp at any DPI while matching the active theme colours.

use std::f32::consts::PI;

use egui::{
    Align2, Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, TextStyle, Ui, Vec2,
    pos2, vec2,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Branch,
    Fetch,
    Pull,
    Push,
    Refresh,
    Stash,
    StashPop,
    FolderOpen,
    Clone,
    Plus,
    Minus,
    Tag,
    Search,
    Warning,
    Close,
    Keyboard,
    File,
    Folder,
    Graph,
    Review,
    Map,
    Changes,
    Terminal,
    Command,
    Swap,
    Check,
    ChevronRight,
    ChevronDown,
    ChevronUp,
    Merge,
    Rebase,
    EyeOff,
}

/// Paints `icon` fitted inside `rect` with `color`.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let side = rect.width().min(rect.height());
    let origin = rect.center() - vec2(side * 0.5, side * 0.5);
    let pt = |x: f32, y: f32| pos2(origin.x + x * side, origin.y + y * side);
    let sw = (side * 0.105).clamp(1.2, 2.0);
    let stroke = Stroke::new(sw, color);

    match icon {
        Icon::Branch => {
            let r = side * 0.12;
            // Left vertical trunk
            painter.line_segment([pt(0.28, 0.22 + 0.12), pt(0.28, 0.78 - 0.12)], stroke);
            // Branch curve from bottom-left to top-right
            painter.add(Shape::line(
                vec![
                    pt(0.28, 0.66),
                    pt(0.32, 0.52),
                    pt(0.46, 0.44),
                    pt(0.64, 0.40),
                    pt(0.72, 0.34),
                ],
                stroke,
            ));
            // Three commit nodes
            painter.circle_stroke(pt(0.28, 0.22), r, stroke);
            painter.circle_stroke(pt(0.28, 0.78), r, stroke);
            painter.circle_stroke(pt(0.72, 0.24), r, stroke);
        }
        Icon::Fetch => {
            // Two opposing circular sync arcs with arrowheads
            let center = rect.center();
            let radius = side * 0.34;
            paint_arc(painter, center, radius, -0.78 * PI, -0.15 * PI, stroke);
            paint_arrow_tip(painter, center, radius, -0.15 * PI, 1.0, side * 0.18, stroke);
            paint_arc(painter, center, radius, 0.22 * PI, 0.85 * PI, stroke);
            paint_arrow_tip(painter, center, radius, 0.85 * PI, 1.0, side * 0.18, stroke);
        }
        Icon::Refresh => {
            // Single 270-degree circular arrow
            let center = rect.center();
            let radius = side * 0.34;
            paint_arc(painter, center, radius, -0.75 * PI, 0.75 * PI, stroke);
            paint_arrow_tip(painter, center, radius, 0.75 * PI, 1.0, side * 0.20, stroke);
        }
        Icon::Pull => {
            // Downward arrow into a subtle base tray
            painter.line_segment([pt(0.50, 0.16), pt(0.50, 0.68)], stroke);
            painter.add(Shape::line(vec![pt(0.28, 0.48), pt(0.50, 0.70), pt(0.72, 0.48)], stroke));
            painter.line_segment([pt(0.22, 0.84), pt(0.78, 0.84)], stroke);
        }
        Icon::Push => {
            // Upward arrow from a subtle base tray
            painter.line_segment([pt(0.50, 0.70), pt(0.50, 0.18)], stroke);
            painter.add(Shape::line(vec![pt(0.28, 0.38), pt(0.50, 0.16), pt(0.72, 0.38)], stroke));
            painter.line_segment([pt(0.22, 0.84), pt(0.78, 0.84)], stroke);
        }
        Icon::Stash => {
            // Archive box (lid + body + handle)
            let lid = Rect::from_min_max(pt(0.14, 0.20), pt(0.86, 0.38));
            let body = Rect::from_min_max(pt(0.20, 0.38), pt(0.80, 0.82));
            painter.rect_stroke(lid, side * 0.08, stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(body, side * 0.08, stroke, egui::StrokeKind::Middle);
            painter.line_segment([pt(0.40, 0.56), pt(0.60, 0.56)], stroke);
        }
        Icon::StashPop => {
            // Open tray with upward arrow
            painter.add(Shape::line(
                vec![pt(0.18, 0.58), pt(0.18, 0.82), pt(0.82, 0.82), pt(0.82, 0.58)],
                stroke,
            ));
            painter.line_segment([pt(0.50, 0.64), pt(0.50, 0.20)], stroke);
            painter.add(Shape::line(vec![pt(0.32, 0.38), pt(0.50, 0.18), pt(0.68, 0.38)], stroke));
        }
        Icon::FolderOpen => {
            // Folder outline with tab
            painter.add(Shape::closed_line(
                vec![
                    pt(0.14, 0.26),
                    pt(0.42, 0.26),
                    pt(0.50, 0.36),
                    pt(0.86, 0.36),
                    pt(0.86, 0.78),
                    pt(0.14, 0.78),
                ],
                stroke,
            ));
        }
        Icon::Clone => {
            // Cloud/download arrow into box
            painter.add(Shape::line(
                vec![pt(0.18, 0.60), pt(0.18, 0.82), pt(0.82, 0.82), pt(0.82, 0.60)],
                stroke,
            ));
            painter.line_segment([pt(0.50, 0.18), pt(0.50, 0.62)], stroke);
            painter.add(Shape::line(vec![pt(0.32, 0.44), pt(0.50, 0.64), pt(0.68, 0.44)], stroke));
        }
        Icon::Plus => {
            painter.line_segment([pt(0.50, 0.20), pt(0.50, 0.80)], stroke);
            painter.line_segment([pt(0.20, 0.50), pt(0.80, 0.50)], stroke);
        }
        Icon::Minus => {
            painter.line_segment([pt(0.20, 0.50), pt(0.80, 0.50)], stroke);
        }
        Icon::Tag => {
            // Angled price/git tag outline with eyelet
            painter.add(Shape::closed_line(
                vec![
                    pt(0.18, 0.18),
                    pt(0.52, 0.18),
                    pt(0.84, 0.50),
                    pt(0.50, 0.84),
                    pt(0.18, 0.52),
                ],
                stroke,
            ));
            painter.circle_filled(pt(0.35, 0.35), side * 0.065, color);
        }
        Icon::Search => {
            painter.circle_stroke(pt(0.44, 0.44), side * 0.26, stroke);
            painter.line_segment([pt(0.64, 0.64), pt(0.84, 0.84)], stroke);
        }
        Icon::Warning => {
            painter.add(Shape::closed_line(
                vec![pt(0.50, 0.14), pt(0.88, 0.82), pt(0.12, 0.82)],
                stroke,
            ));
            painter.line_segment([pt(0.50, 0.40), pt(0.50, 0.60)], stroke);
            painter.circle_filled(pt(0.50, 0.72), side * 0.055, color);
        }
        Icon::Close => {
            painter.line_segment([pt(0.24, 0.24), pt(0.76, 0.76)], stroke);
            painter.line_segment([pt(0.76, 0.24), pt(0.24, 0.76)], stroke);
        }
        Icon::Keyboard => {
            let body = Rect::from_min_max(pt(0.12, 0.26), pt(0.88, 0.76));
            painter.rect_stroke(body, side * 0.10, stroke, egui::StrokeKind::Middle);
            for x in [0.28, 0.43, 0.57, 0.72] {
                painter.circle_filled(pt(x, 0.44), side * 0.045, color);
            }
            painter.line_segment([pt(0.32, 0.62), pt(0.68, 0.62)], stroke);
        }
        Icon::File => {
            // Page with a folded top-right corner
            painter.add(Shape::closed_line(
                vec![pt(0.22, 0.12), pt(0.58, 0.12), pt(0.80, 0.34), pt(0.80, 0.88), pt(0.22, 0.88)],
                stroke,
            ));
            painter.add(Shape::line(vec![pt(0.58, 0.12), pt(0.58, 0.34), pt(0.80, 0.34)], stroke));
        }
        Icon::Folder => {
            painter.add(Shape::closed_line(
                vec![pt(0.12, 0.24), pt(0.40, 0.24), pt(0.48, 0.34), pt(0.88, 0.34), pt(0.88, 0.80), pt(0.12, 0.80)],
                stroke,
            ));
        }
        Icon::Graph => {
            // Two lanes with commits and a merge curve
            painter.line_segment([pt(0.30, 0.12), pt(0.30, 0.88)], stroke);
            painter.add(Shape::line(vec![pt(0.70, 0.30), pt(0.70, 0.50), pt(0.55, 0.64), pt(0.32, 0.72)], stroke));
            painter.circle_filled(pt(0.30, 0.28), side * 0.09, color);
            painter.circle_filled(pt(0.70, 0.30), side * 0.09, color);
            painter.circle_filled(pt(0.30, 0.72), side * 0.09, color);
        }
        Icon::Review => {
            // Split diff: two panes with lines
            let left = Rect::from_min_max(pt(0.10, 0.16), pt(0.48, 0.84));
            let right = Rect::from_min_max(pt(0.52, 0.16), pt(0.90, 0.84));
            painter.rect_stroke(left, side * 0.06, stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(right, side * 0.06, stroke, egui::StrokeKind::Middle);
            painter.line_segment([pt(0.18, 0.36), pt(0.40, 0.36)], stroke);
            painter.line_segment([pt(0.60, 0.50), pt(0.82, 0.50)], stroke);
            painter.line_segment([pt(0.18, 0.64), pt(0.34, 0.64)], stroke);
        }
        Icon::Map => {
            // Connected nodes
            let nodes = [pt(0.22, 0.26), pt(0.74, 0.22), pt(0.50, 0.56), pt(0.24, 0.80), pt(0.80, 0.76)];
            for (a, b) in [(0, 2), (1, 2), (2, 3), (2, 4), (0, 1)] {
                painter.line_segment([nodes[a], nodes[b]], Stroke::new(sw * 0.8, color));
            }
            for node in nodes {
                painter.rect_filled(Rect::from_center_size(node, vec2(side * 0.18, side * 0.14)), 1.0, color);
            }
        }
        Icon::Changes => {
            // Page with plus/minus
            painter.add(Shape::closed_line(
                vec![pt(0.20, 0.10), pt(0.62, 0.10), pt(0.82, 0.30), pt(0.82, 0.90), pt(0.20, 0.90)],
                stroke,
            ));
            painter.line_segment([pt(0.51, 0.34), pt(0.51, 0.58)], stroke);
            painter.line_segment([pt(0.39, 0.46), pt(0.63, 0.46)], stroke);
            painter.line_segment([pt(0.39, 0.72), pt(0.63, 0.72)], stroke);
        }
        Icon::Terminal => {
            painter.add(Shape::line(vec![pt(0.16, 0.26), pt(0.44, 0.50), pt(0.16, 0.74)], stroke));
            painter.line_segment([pt(0.50, 0.78), pt(0.86, 0.78)], stroke);
        }
        Icon::Command => {
            // Command palette: a prompt box with a chevron
            let body = Rect::from_min_max(pt(0.10, 0.22), pt(0.90, 0.78));
            painter.rect_stroke(body, side * 0.10, stroke, egui::StrokeKind::Middle);
            painter.add(Shape::line(vec![pt(0.26, 0.38), pt(0.40, 0.50), pt(0.26, 0.62)], stroke));
            painter.line_segment([pt(0.48, 0.62), pt(0.72, 0.62)], stroke);
        }
        Icon::Swap => {
            painter.line_segment([pt(0.16, 0.34), pt(0.84, 0.34)], stroke);
            painter.add(Shape::line(vec![pt(0.66, 0.18), pt(0.84, 0.34), pt(0.66, 0.50)], stroke));
            painter.line_segment([pt(0.16, 0.66), pt(0.84, 0.66)], stroke);
            painter.add(Shape::line(vec![pt(0.34, 0.50), pt(0.16, 0.66), pt(0.34, 0.82)], stroke));
        }
        Icon::Check => {
            painter.add(Shape::line(vec![pt(0.18, 0.52), pt(0.40, 0.74), pt(0.82, 0.28)], stroke));
        }
        Icon::ChevronRight => {
            painter.add(Shape::line(vec![pt(0.38, 0.22), pt(0.66, 0.50), pt(0.38, 0.78)], stroke));
        }
        Icon::ChevronDown => {
            painter.add(Shape::line(vec![pt(0.22, 0.38), pt(0.50, 0.66), pt(0.78, 0.38)], stroke));
        }
        Icon::ChevronUp => {
            painter.add(Shape::line(vec![pt(0.22, 0.62), pt(0.50, 0.34), pt(0.78, 0.62)], stroke));
        }
        Icon::Merge => {
            // Two lines joining into one
            painter.line_segment([pt(0.30, 0.20), pt(0.30, 0.84)], stroke);
            painter.add(Shape::line(vec![pt(0.72, 0.20), pt(0.72, 0.40), pt(0.30, 0.66)], stroke));
            painter.circle_stroke(pt(0.30, 0.18), side * 0.08, stroke);
            painter.circle_stroke(pt(0.72, 0.18), side * 0.08, stroke);
        }
        Icon::Rebase => {
            // A commit moved along a line
            painter.line_segment([pt(0.50, 0.10), pt(0.50, 0.34)], stroke);
            painter.line_segment([pt(0.50, 0.66), pt(0.50, 0.90)], stroke);
            painter.circle_stroke(pt(0.50, 0.50), side * 0.16, stroke);
        }
        Icon::EyeOff => {
            painter.add(Shape::line(
                vec![pt(0.10, 0.50), pt(0.30, 0.32), pt(0.50, 0.26), pt(0.70, 0.32), pt(0.90, 0.50), pt(0.70, 0.68), pt(0.50, 0.74), pt(0.30, 0.68), pt(0.10, 0.50)],
                stroke,
            ));
            painter.circle_stroke(pt(0.50, 0.50), side * 0.11, stroke);
            painter.line_segment([pt(0.16, 0.16), pt(0.84, 0.84)], stroke);
        }
    }
}

fn paint_arc(painter: &Painter, center: Pos2, radius: f32, start: f32, end: f32, stroke: Stroke) {
    const STEPS: usize = 16;
    let points: Vec<Pos2> = (0..=STEPS)
        .map(|i| {
            let t = i as f32 / STEPS as f32;
            let angle = start + (end - start) * t;
            pos2(center.x + radius * angle.cos(), center.y + radius * angle.sin())
        })
        .collect();
    painter.add(Shape::line(points, stroke));
}

fn paint_arrow_tip(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    angle: f32,
    dir: f32,
    size: f32,
    stroke: Stroke,
) {
    let tip = pos2(center.x + radius * angle.cos(), center.y + radius * angle.sin());
    // Tangent along arc direction
    let tx = -angle.sin() * dir;
    let ty = angle.cos() * dir;
    let nx = angle.cos();
    let ny = angle.sin();
    let wing1 = pos2(tip.x - tx * size + nx * size * 0.7, tip.y - ty * size + ny * size * 0.7);
    let wing2 = pos2(tip.x - tx * size - nx * size * 0.7, tip.y - ty * size - ny * size * 0.7);
    painter.add(Shape::line(vec![wing1, tip, wing2], stroke));
}

/// Allocates and paints an inline icon widget.
pub fn inline(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if ui.is_rect_visible(rect) {
        paint(ui.painter(), rect, icon, color);
    }
    response
}

/// Standard button with a leading vector icon and text label.
pub fn button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    button_min_size(ui, icon, label, Vec2::ZERO)
}

/// Standard button with a leading vector icon, text label, and minimum size.
pub fn button_min_size(ui: &mut Ui, icon: Icon, label: &str, min_size: Vec2) -> Response {
    let font = TextStyle::Button.resolve(ui.style());
    let padding = ui.spacing().button_padding;
    let icon_size = 14.0;
    let gap = 6.0;
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, Color32::WHITE);
    let content_size = vec2(icon_size + gap + galley.size().x, galley.size().y.max(icon_size));
    let desired = (content_size + padding * 2.0).max(min_size);

    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        let expand_rect = rect.expand(visuals.expansion);
        ui.painter().rect(
            expand_rect,
            visuals.corner_radius,
            visuals.weak_bg_fill,
            visuals.bg_stroke,
            egui::StrokeKind::Inside,
        );
        if response.has_focus() {
            ui.painter().rect_stroke(
                expand_rect.expand(1.0),
                visuals.corner_radius,
                ui.visuals().selection.stroke,
                egui::StrokeKind::Outside,
            );
        }

        let fg = visuals.fg_stroke.color;
        let content_left = rect.center().x - content_size.x * 0.5;
        let icon_rect = Rect::from_center_size(
            pos2(content_left + icon_size * 0.5, rect.center().y),
            vec2(icon_size, icon_size),
        );
        paint(ui.painter(), icon_rect, icon, fg);
        ui.painter().galley(
            pos2(content_left + icon_size + gap, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
    }
    response
}

/// Toolbar button with a large icon above a small label (GitKraken style).
pub fn tool_button(ui: &mut Ui, icon: Icon, label: &str, enabled: bool) -> Response {
    let font = TextStyle::Small.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, Color32::WHITE);
    let width = galley.size().x.max(22.0) + 16.0;
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(width, 46.0), sense);
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        if enabled && (response.hovered() || response.is_pointer_button_down_on()) {
            ui.painter().rect_filled(rect, 6.0, visuals.weak_bg_fill);
        }
        let color = if enabled { ui.visuals().text_color() } else { ui.visuals().weak_text_color().gamma_multiply(0.6) };
        let icon_rect = Rect::from_center_size(pos2(rect.center().x, rect.top() + 16.0), vec2(20.0, 20.0));
        paint(ui.painter(), icon_rect, icon, color);
        ui.painter().galley(pos2(rect.center().x - galley.size().x / 2.0, rect.bottom() - galley.size().y - 3.0), galley, color);
    }
    response
}

/// Square icon-only button (e.g. refresh, help).
pub fn icon_button(ui: &mut Ui, icon: Icon) -> Response {
    icon_button_sized(ui, icon, 14.0, ui.spacing().interact_size.y)
}

/// Compact square icon-only button (e.g. stage/unstage `+` / `-` on file rows).
pub fn small_icon_button(ui: &mut Ui, icon: Icon) -> Response {
    icon_button_sized(ui, icon, 11.0, 19.0)
}

fn icon_button_sized(ui: &mut Ui, icon: Icon, icon_size: f32, box_size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(box_size, box_size), Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        let expand_rect = rect.expand(visuals.expansion);
        ui.painter().rect(
            expand_rect,
            visuals.corner_radius,
            visuals.weak_bg_fill,
            visuals.bg_stroke,
            egui::StrokeKind::Inside,
        );
        if response.has_focus() {
            ui.painter().rect_stroke(
                expand_rect.expand(1.0),
                visuals.corner_radius,
                ui.visuals().selection.stroke,
                egui::StrokeKind::Outside,
            );
        }
        let icon_rect = Rect::from_center_size(rect.center(), vec2(icon_size, icon_size));
        paint(ui.painter(), icon_rect, icon, visuals.fg_stroke.color);
    }
    response
}

/// Paints a small solid dot (e.g. for the active branch indicator).
pub fn dot(ui: &mut Ui, radius: f32, color: Option<Color32>) {
    let side = radius * 2.0 + 4.0;
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    if let Some(color) = color
        && ui.is_rect_visible(rect)
    {
        ui.painter().circle_filled(rect.center(), radius, color);
    }
}

/// Paints a compact text badge (unused placeholder avoided — kept minimal).
#[allow(dead_code)]
pub fn badge_text(ui: &mut Ui, text: &str, color: Color32) {
    let font = TextStyle::Small.resolve(ui.style());
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 16.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    }
}
