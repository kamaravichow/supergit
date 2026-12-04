//! Activity strip above the commit graph: commits over time as a sparkline,
//! with markers for branches/tags, the HEAD commit and the rows in view.
//! Clicking or dragging on it jumps to the nearest commit at that time.

use egui::{Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use git2::Oid;

use crate::git::{CommitInfo, RefLabelKind};
use crate::state::HistoryState;
use crate::ui::theme;

const HEIGHT: f32 = 46.0;
/// Horizontal pixels per activity bucket.
const BUCKET_PX: f32 = 4.0;
const MARKER_SIZE: f32 = 3.5;
const HEAD_COLOR: Color32 = Color32::from_rgb(60, 210, 90);

/// Maps commit times onto the strip's x axis (oldest left, newest right).
struct TimeAxis {
    rect: Rect,
    start: i64,
    span: f32,
}

impl TimeAxis {
    fn new(rect: Rect, commits: impl Iterator<Item = i64> + Clone) -> Option<Self> {
        let start = commits.clone().min()?;
        let end = commits.max()?;
        Some(Self { rect, start, span: (end - start).max(1) as f32 })
    }

    fn x(&self, time: i64) -> f32 {
        self.rect.left() + (time - self.start) as f32 / self.span * self.rect.width()
    }

    fn time(&self, x: f32) -> i64 {
        let t = ((x - self.rect.left()) / self.rect.width()).clamp(0.0, 1.0);
        self.start + (t * self.span) as i64
    }
}

/// Draws the strip; returns the commit to jump to when it was clicked.
pub fn show(ui: &mut Ui, history: &HistoryState, visible: &[usize], head: Option<Oid>) -> Option<Oid> {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, ui.visuals().extreme_bg_color);

    let commits: Vec<&CommitInfo> = visible.iter().map(|&i| &history.commits[i]).collect();
    let plot = rect.shrink2(vec2(12.0, 0.0));
    let axis = TimeAxis::new(plot, commits.iter().map(|c| c.time))?;
    let line_area = Rect::from_min_max(pos2(plot.left(), rect.top() + 6.0), pos2(plot.right(), rect.bottom() - 14.0));

    paint_viewport(&painter, &axis, &commits, &history.viewport, rect, ui.visuals().selection.bg_fill);
    paint_activity_line(&painter, &axis, &commits, line_area, ui.visuals().dark_mode);
    paint_ref_markers(&painter, &axis, &commits, history, rect.bottom() - 6.0);
    if let Some(head) = commits.iter().find(|c| Some(c.id) == head) {
        let x = axis.x(head.time);
        painter.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(2.0, HEAD_COLOR));
    }
    if let Some(selected) = history.selected.as_ref() {
        let x = axis.x(selected.time);
        let color = ui.visuals().strong_text_color();
        painter.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.0, color));
    }

    let pointer_x = response.interact_pointer_pos().or(response.hover_pos()).map(|p| p.x);
    if let Some(x) = response.hover_pos().map(|p| p.x) {
        let time = axis.time(x);
        painter.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], ui.visuals().widgets.hovered.fg_stroke);
        response.clone().on_hover_text(theme::short_date(time));
    }
    let jump = response.clicked() || response.dragged();
    pointer_x.filter(|_| jump).and_then(|x| nearest_commit(&commits, axis.time(x)))
}

/// Shades the time span of the rows currently shown in the list.
fn paint_viewport(
    painter: &egui::Painter,
    axis: &TimeAxis,
    commits: &[&CommitInfo],
    viewport: &std::ops::Range<usize>,
    rect: Rect,
    color: Color32,
) {
    let times = commits.get(viewport.clone()).unwrap_or_default().iter().map(|c| c.time);
    let (Some(min), Some(max)) = (times.clone().min(), times.max()) else { return };
    let (left, right) = (axis.x(min), axis.x(max));
    let shade = Rect::from_min_max(pos2(left - 2.0, rect.top()), pos2(right + 2.0, rect.bottom()));
    painter.rect_filled(shade, 0.0, color.gamma_multiply(0.35));
}

fn paint_activity_line(painter: &egui::Painter, axis: &TimeAxis, commits: &[&CommitInfo], area: Rect, dark: bool) {
    let bucket_count = ((area.width() / BUCKET_PX) as usize).max(2);
    let mut counts = vec![0.0_f32; bucket_count];
    for commit in commits {
        let t = (axis.x(commit.time) - area.left()) / area.width();
        let bucket = ((t * (bucket_count - 1) as f32).round() as usize).min(bucket_count - 1);
        counts[bucket] += 1.0;
    }
    let smoothed = smooth(&counts);
    let peak = smoothed.iter().copied().fold(0.0_f32, f32::max).max(1.0);

    let points: Vec<Pos2> = smoothed
        .iter()
        .enumerate()
        .map(|(i, value)| {
            let x = area.left() + i as f32 / (bucket_count - 1) as f32 * area.width();
            pos2(x, area.bottom() - value / peak * area.height())
        })
        .collect();
    let color = if dark { Color32::from_rgb(38, 166, 154) } else { Color32::from_rgb(0, 128, 118) };
    painter.add(Shape::line(points, Stroke::new(1.5, color)));
}

/// A light 3-tap blur so single commits read as bumps rather than spikes.
fn smooth(values: &[f32]) -> Vec<f32> {
    (0..values.len())
        .map(|i| {
            let prev = if i > 0 { values[i - 1] } else { values[i] };
            let next = values.get(i + 1).copied().unwrap_or(values[i]);
            prev * 0.25 + values[i] * 0.5 + next * 0.25
        })
        .collect()
}

fn paint_ref_markers(painter: &egui::Painter, axis: &TimeAxis, commits: &[&CommitInfo], history: &HistoryState, y: f32) {
    for commit in commits {
        let Some(label) = history.labels.get(&commit.id).and_then(|labels| labels.first()) else { continue };
        let color = match label.kind {
            RefLabelKind::Tag => theme::ref_label_color(RefLabelKind::Tag),
            RefLabelKind::Head => HEAD_COLOR,
            _ => theme::lane_color(1),
        };
        let center = pos2(axis.x(commit.time), y);
        painter.rect_filled(Rect::from_center_size(center, vec2(MARKER_SIZE, MARKER_SIZE)), 0.0, color);
    }
}

fn nearest_commit(commits: &[&CommitInfo], time: i64) -> Option<Oid> {
    commits.iter().min_by_key(|c| (c.time - time).abs()).map(|c| c.id)
}
