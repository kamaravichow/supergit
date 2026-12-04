//! Draws the code map and handles panning, zooming and clicks. Drag empty
//! space (or scroll) to pan; pinch or hold the command key while scrolling
//! to zoom around the pointer.

use egui::epaint::CubicBezierShape;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};

use super::layout::{Endpoint, MapLayout};
use crate::codemap::{CodeMap, FileCategory};
use crate::state::CodeMapState;
use crate::ui::icons::{self, Icon};

const MIN_ZOOM: f32 = 0.08;
const MAX_ZOOM: f32 = 2.5;
/// Below this zoom, file names are not drawn.
const LABEL_ZOOM: f32 = 0.35;
const IMPORTS_COLOR: Color32 = Color32::from_rgb(46, 196, 170);
const IMPORTED_BY_COLOR: Color32 = Color32::from_rgb(230, 80, 150);
const MATCH_COLOR: Color32 = Color32::from_rgb(240, 200, 60);

pub fn category_color(category: FileCategory) -> Color32 {
    match category {
        FileCategory::Code => Color32::from_rgb(214, 56, 140),
        FileCategory::Test => Color32::from_rgb(236, 160, 50),
        FileCategory::Docs => Color32::from_rgb(40, 190, 170),
        FileCategory::Config => Color32::from_rgb(80, 140, 240),
        FileCategory::Asset => Color32::from_rgb(160, 90, 230),
        FileCategory::Other => Color32::from_gray(140),
    }
}

/// What the user did on the canvas this frame.
#[derive(Default)]
pub struct CanvasEvents {
    pub clicked_file: Option<usize>,
    pub clicked_empty: bool,
    pub toggled_group: Option<String>,
}

/// World ↔ screen mapping for one frame.
struct Transform {
    origin: Pos2,
    offset: Vec2,
    zoom: f32,
}

impl Transform {
    fn point(&self, world: Pos2) -> Pos2 {
        self.origin + self.offset + world.to_vec2() * self.zoom
    }

    fn rect(&self, world: Rect) -> Rect {
        Rect::from_min_max(self.point(world.min), self.point(world.max))
    }
}

pub fn show(ui: &mut Ui, map: &CodeMap, layout: &MapLayout, state: &mut CodeMapState) -> CanvasEvents {
    let canvas = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(canvas, Sense::click_and_drag());
    let painter = ui.painter_at(canvas);
    painter.rect_filled(canvas, 0.0, ui.visuals().extreme_bg_color);

    apply_view_requests(state, layout, canvas);
    handle_pan_zoom(ui, &response, canvas, state);
    let transform = Transform { origin: canvas.min, offset: state.view.offset, zoom: state.view.zoom };

    let mut events = CanvasEvents::default();
    if response.clicked() {
        events.clicked_empty = true;
    }
    let search = state.view.search.trim().to_lowercase();
    paint_groups(ui, &painter, layout, &transform, canvas, &mut events);
    paint_edges(&painter, layout, &transform, state.view.selected, ui.visuals().dark_mode);
    paint_nodes(ui, &painter, map, layout, &transform, canvas, state.view.selected, &search, &mut events);
    events
}

fn apply_view_requests(state: &mut CodeMapState, layout: &MapLayout, canvas: Rect) {
    let view = &mut state.view;
    if std::mem::take(&mut view.fit_requested) && layout.bounds.is_positive() {
        let bounds = layout.bounds.expand(40.0);
        view.zoom = (canvas.width() / bounds.width()).min(canvas.height() / bounds.height()).clamp(MIN_ZOOM, 1.0);
        view.offset = canvas.size() / 2.0 - bounds.center().to_vec2() * view.zoom;
    }
    if let Some(world) = view.center_on.take() {
        view.zoom = view.zoom.max(0.6);
        view.offset = canvas.size() / 2.0 - world.to_vec2() * view.zoom;
    }
}

fn handle_pan_zoom(ui: &Ui, response: &egui::Response, canvas: Rect, state: &mut CodeMapState) {
    let view = &mut state.view;
    if response.dragged() {
        view.offset += response.drag_delta();
    }
    if !response.hovered() {
        return;
    }
    let (zoom_delta, scroll, pointer, command) =
        ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta(), i.pointer.hover_pos(), i.modifiers.command));
    let zoom_factor = if command && scroll.y != 0.0 { (scroll.y / 200.0).exp() } else { zoom_delta };
    if zoom_factor != 1.0 {
        let anchor = pointer.unwrap_or(canvas.center()) - canvas.min;
        let new_zoom = (view.zoom * zoom_factor).clamp(MIN_ZOOM, MAX_ZOOM);
        // Keep the world point under the pointer fixed.
        let world = (anchor - view.offset) / view.zoom;
        view.offset = anchor - world * new_zoom;
        view.zoom = new_zoom;
    } else if scroll != Vec2::ZERO {
        view.offset += scroll;
    }
}

fn paint_groups(ui: &Ui, painter: &egui::Painter, layout: &MapLayout, transform: &Transform, canvas: Rect, events: &mut CanvasEvents) {
    let visuals = ui.visuals();
    for (index, group) in layout.groups.iter().enumerate() {
        let rect = transform.rect(group.rect);
        if !rect.intersects(canvas) {
            continue;
        }
        painter.rect(rect, 6.0, visuals.panel_fill, Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color), egui::StrokeKind::Inside);
        let header = transform.rect(group.header());
        let response = ui.interact(header, ui.scope_id().with(("map-group", index)), Sense::click());
        if response.hovered() {
            painter.rect_filled(header, 6.0, visuals.widgets.hovered.weak_bg_fill);
        }
        if transform.zoom >= 0.15 {
            let font = FontId::proportional((13.0 * transform.zoom).clamp(8.0, 16.0));
            let chevron = if group.collapsed { Icon::ChevronRight } else { Icon::ChevronDown };
            let icon_size = 10.0 * transform.zoom.max(0.6);
            let icon_rect = Rect::from_center_size(pos2(header.left() + 12.0 * transform.zoom.max(0.6), header.center().y), vec2(icon_size, icon_size));
            icons::paint(painter, icon_rect, chevron, visuals.weak_text_color());
            let label = if group.dir.is_empty() { "/ (root)".to_owned() } else { format!("{}/", group.dir) };
            painter.with_clip_rect(header.intersect(canvas)).text(
                pos2(icon_rect.right() + 6.0, header.center().y),
                Align2::LEFT_CENTER,
                label,
                font.clone(),
                visuals.text_color(),
            );
            if group.collapsed {
                painter.text(
                    pos2(rect.left() + 12.0, (header.bottom() + rect.bottom()) / 2.0),
                    Align2::LEFT_CENTER,
                    format!("{} files", group.files.len()),
                    FontId::proportional((11.5 * transform.zoom).clamp(7.0, 13.0)),
                    visuals.weak_text_color(),
                );
            }
        }
        if response.on_hover_text("Click to fold or unfold this folder").clicked() {
            events.toggled_group = Some(group.dir.clone());
        }
    }
}

/// Which way an edge relates to the selected file.
fn edge_role(files: &[(usize, usize)], selected: Option<usize>) -> Option<Color32> {
    let selected = selected?;
    if files.iter().any(|&(from, _)| from == selected) {
        Some(IMPORTS_COLOR)
    } else if files.iter().any(|&(_, to)| to == selected) {
        Some(IMPORTED_BY_COLOR)
    } else {
        None
    }
}

fn paint_edges(painter: &egui::Painter, layout: &MapLayout, transform: &Transform, selected: Option<usize>, dark: bool) {
    let base = if dark { Color32::from_gray(150) } else { Color32::from_gray(90) };
    let faint = base.gamma_multiply(if selected.is_some() { 0.10 } else { 0.35 });
    // Faint edges first, highlighted ones on top.
    let mut highlighted = Vec::new();
    for edge in &layout.edges {
        match edge_role(&edge.files, selected) {
            Some(color) => highlighted.push((edge, color)),
            None => paint_edge(painter, layout, transform, edge.from, edge.to, Stroke::new(1.0, faint)),
        }
    }
    for (edge, color) in highlighted {
        paint_edge(painter, layout, transform, edge.from, edge.to, Stroke::new(2.0, color));
    }
}

/// A curved connector from the side of one box to the facing side of another,
/// ending in an arrowhead.
fn paint_edge(painter: &egui::Painter, layout: &MapLayout, transform: &Transform, from: Endpoint, to: Endpoint, stroke: Stroke) {
    let a = transform.rect(layout.endpoint_rect(from));
    let b = transform.rect(layout.endpoint_rect(to));
    if !a.is_positive() || !b.is_positive() {
        return;
    }
    let clip = painter.clip_rect();
    if !a.union(b).intersects(clip) {
        return;
    }
    let (start, end, out_dir, in_dir) = if b.center().x > a.right() {
        (a.right_center(), b.left_center(), 1.0, -1.0)
    } else if b.center().x < a.left() {
        (a.left_center(), b.right_center(), -1.0, 1.0)
    } else {
        (a.right_center(), b.right_center(), 1.0, 1.0)
    };
    let reach = ((end.x - start.x).abs() * 0.5).max(40.0 * transform.zoom);
    let points = [start, start + vec2(reach * out_dir, 0.0), end + vec2(reach * in_dir, 0.0), end];
    painter.add(CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, stroke));

    let head = (6.0 * transform.zoom).clamp(3.0, 8.0);
    let tip = end;
    let back = vec2(head * in_dir, 0.0);
    painter.add(Shape::convex_polygon(
        vec![tip, tip + back + vec2(0.0, -head * 0.6), tip + back + vec2(0.0, head * 0.6)],
        stroke.color,
        Stroke::NONE,
    ));
}

#[allow(clippy::too_many_arguments)]
fn paint_nodes(
    ui: &Ui,
    painter: &egui::Painter,
    map: &CodeMap,
    layout: &MapLayout,
    transform: &Transform,
    canvas: Rect,
    selected: Option<usize>,
    search: &str,
    events: &mut CanvasEvents,
) {
    let visuals = ui.visuals();
    let related = related_files(map, selected);
    for (index, world) in layout.nodes.iter().enumerate() {
        let Some(world) = world else { continue };
        let rect = transform.rect(*world);
        if !rect.intersects(canvas) {
            continue;
        }
        let file = &map.files[index];
        let color = category_color(file.category);
        let is_selected = selected == Some(index);
        let dimmed = selected.is_some() && !is_selected && !related.contains(&index);
        let is_match = !search.is_empty() && file.path.to_lowercase().contains(search);
        let alpha = if dimmed { 0.35 } else { 1.0 };

        let response = ui.interact(rect, ui.scope_id().with(("map-node", index)), Sense::click());
        let fill = if response.hovered() { visuals.widgets.hovered.weak_bg_fill } else { visuals.faint_bg_color };
        let stroke_color = if is_match { MATCH_COLOR } else { color.gamma_multiply(alpha) };
        let stroke_width = if is_selected { 2.5 } else { 1.2 };
        painter.rect(rect, 3.0, fill.gamma_multiply(alpha.max(0.6)), Stroke::new(stroke_width, stroke_color), egui::StrokeKind::Inside);
        if is_selected {
            painter.rect_stroke(rect.expand(3.0), 5.0, Stroke::new(1.0, color.gamma_multiply(0.5)), egui::StrokeKind::Outside);
        }
        if transform.zoom >= LABEL_ZOOM {
            let font = FontId::proportional((12.5 * transform.zoom).clamp(8.0, 15.0));
            let text_color = visuals.text_color().gamma_multiply(alpha);
            let clip = rect.shrink(4.0).intersect(canvas);
            painter.with_clip_rect(clip).text(pos2(rect.left() + 8.0 * transform.zoom, rect.center().y), Align2::LEFT_CENTER, &file.name, font.clone(), text_color);
            if transform.zoom >= 0.8 && file.lines > 0 {
                painter.with_clip_rect(clip).text(
                    pos2(rect.right() - 6.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    file.lines.to_string(),
                    FontId::proportional(10.5),
                    visuals.weak_text_color().gamma_multiply(alpha),
                );
            }
        }
        if response.on_hover_text(format!("{}\n{} · {} lines", file.path, file.category.label(), file.lines)).clicked() {
            events.clicked_file = Some(index);
        }
    }
}

/// The selected file plus everything it imports or is imported by.
fn related_files(map: &CodeMap, selected: Option<usize>) -> Vec<usize> {
    let Some(selected) = selected else { return Vec::new() };
    map.edges
        .iter()
        .filter_map(|&(from, to)| match (from == selected, to == selected) {
            (true, _) => Some(to),
            (_, true) => Some(from),
            _ => None,
        })
        .collect()
}
