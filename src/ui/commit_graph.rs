//! Commit graph table in the style of GitLens: an activity strip, then one row
//! per commit with columns for refs, graph lanes, message, change size,
//! author, date and SHA. Column widths can be dragged in the header.

use std::sync::Arc;
use std::time::Duration;

use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Galley, Id, Mesh, Painter, Pos2, Rect,
    ScrollArea, Sense, Shape, Stroke, Ui, pos2, vec2,
};

use crate::actions::Action;
use crate::git::graph::{Edge, GraphRow};
use crate::git::{CommitInfo, CommitStats, RefLabel, RefLabelKind};
use crate::state::RepoState;
use crate::ui::icons::{self, Icon};
use crate::ui::{activity_minimap, history, theme};

const ROW_HEIGHT: f32 = 28.0;
const HEADER_HEIGHT: f32 = 22.0;
const LANE_WIDTH: f32 = 18.0;
const GRAPH_PADDING: f32 = 12.0;
const MAX_GRAPH_LANES: usize = 14;
const NODE_RADIUS: f32 = 8.0;
const MERGE_NODE_RADIUS: f32 = 4.0;
const EDGE_WIDTH: f32 = 2.0;
const CORNER_RADIUS: f32 = 7.0;
const MIN_MESSAGE_WIDTH: f32 = 160.0;
const CELL_PADDING: f32 = 8.0;
/// Commits with this many changed lines (or more) get a full-width change bar.
const FULL_BAR_LINES: f32 = 2000.0;

// ----------------------------------------------------------------------------
// Columns

/// User-adjustable column widths, kept in egui memory for the session.
#[derive(Debug, Clone, Copy)]
struct ColumnWidths {
    refs: f32,
    changes: f32,
    author: f32,
    date: f32,
    sha: f32,
}

impl Default for ColumnWidths {
    fn default() -> Self {
        Self { refs: 150.0, changes: 150.0, author: 140.0, date: 110.0, sha: 76.0 }
    }
}

impl ColumnWidths {
    fn load(ui: &Ui) -> Self {
        ui.data(|d| d.get_temp(widths_id())).unwrap_or_default()
    }

    fn store(self, ui: &Ui) {
        ui.data_mut(|d| d.insert_temp(widths_id(), self));
    }
}

fn widths_id() -> Id {
    Id::unique("commit-graph-column-widths")
}

/// A column's horizontal extent in screen space.
#[derive(Debug, Clone, Copy)]
struct Span {
    left: f32,
    right: f32,
}

impl Span {
    fn width(self) -> f32 {
        self.right - self.left
    }

    fn is_visible(self) -> bool {
        self.width() > 1.0
    }

    fn rect(self, row: Rect) -> Rect {
        Rect::from_min_max(pos2(self.left, row.top()), pos2(self.right, row.bottom()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Column {
    Refs,
    Graph,
    Message,
    Changes,
    Author,
    Date,
    Sha,
}

impl Column {
    const ALL: [Column; 7] = [
        Column::Refs,
        Column::Graph,
        Column::Message,
        Column::Changes,
        Column::Author,
        Column::Date,
        Column::Sha,
    ];

    fn title(self) -> &'static str {
        match self {
            Column::Refs => "BRANCH / TAG",
            Column::Graph => "GRAPH",
            Column::Message => "COMMIT MESSAGE",
            Column::Changes => "CHANGES",
            Column::Author => "AUTHOR",
            Column::Date => "COMMIT DATE",
            Column::Sha => "SHA",
        }
    }
}

/// Resolved column positions for one frame.
#[derive(Debug, Clone, Copy)]
struct Columns {
    refs: Span,
    graph: Span,
    message: Span,
    changes: Span,
    author: Span,
    date: Span,
    sha: Span,
}

impl Columns {
    /// Lays columns out left to right; the message column takes what is left.
    /// When space is short, the changes and then the author columns are hidden.
    fn compute(left: f32, total_width: f32, widths: ColumnWidths, graph_width: f32) -> Self {
        let mut widths = widths;
        let fixed = |w: &ColumnWidths| w.refs + graph_width + w.changes + w.author + w.date + w.sha;
        if total_width - fixed(&widths) < MIN_MESSAGE_WIDTH {
            widths.changes = 0.0;
        }
        if total_width - fixed(&widths) < MIN_MESSAGE_WIDTH {
            widths.author = 0.0;
        }
        let message_width = (total_width - fixed(&widths)).max(MIN_MESSAGE_WIDTH);

        let mut x = left;
        let mut next = |width: f32| {
            let span = Span { left: x, right: x + width };
            x += width;
            span
        };
        Self {
            refs: next(widths.refs),
            graph: next(graph_width),
            message: next(message_width),
            changes: next(widths.changes),
            author: next(widths.author),
            date: next(widths.date),
            sha: next(widths.sha),
        }
    }

    fn span(&self, column: Column) -> Span {
        match column {
            Column::Refs => self.refs,
            Column::Graph => self.graph,
            Column::Message => self.message,
            Column::Changes => self.changes,
            Column::Author => self.author,
            Column::Date => self.date,
            Column::Sha => self.sha,
        }
    }

    fn lane_x(&self, lane: usize) -> f32 {
        self.graph.left + GRAPH_PADDING + lane as f32 * LANE_WIDTH
    }
}

// ----------------------------------------------------------------------------
// Entry point

pub fn show(ui: &mut Ui, state: &mut RepoState, actions: &mut Vec<Action>) {
    poll_stats(ui, state);

    let visible = state.history.visible_indices();
    if visible.is_empty() {
        let note = if state.history.commits.is_empty() { "No commits yet" } else { "No commits match the search" };
        ui.centered_and_justified(|ui| ui.weak(note));
        return;
    }

    ui.spacing_mut().item_spacing.y = 0.0;
    if let Some(id) = activity_minimap::show(ui, &state.history, &visible, state.head.commit) {
        state.history.scroll_to_selected = true;
        actions.push(Action::SelectCommit(id));
    }

    let show_graph = state.history.search.trim().is_empty();
    let columns = Columns::compute(ui.max_rect().left(), ui.available_width(), ColumnWidths::load(ui), graph_width(state, show_graph));
    header(ui, &columns);
    state.history.viewport = rows(ui, state, &visible, &columns, show_graph, actions);
}

fn poll_stats(ui: &Ui, state: &mut RepoState) {
    state.history.stats.poll();
    if state.history.stats.is_loading() {
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }
}

fn graph_width(state: &RepoState, show_graph: bool) -> f32 {
    if !show_graph {
        return 0.0;
    }
    let lanes = state.history.graph.iter().map(|r| r.width).max().unwrap_or(1).min(MAX_GRAPH_LANES);
    lanes.saturating_sub(1) as f32 * LANE_WIDTH + GRAPH_PADDING * 2.0
}

// ----------------------------------------------------------------------------
// Header

fn header(ui: &mut Ui, columns: &Columns) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER_HEIGHT), Sense::hover());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect_filled(rect, 0.0, visuals.faint_bg_color);
    painter.line_segment([rect.left_bottom(), rect.right_bottom()], visuals.widgets.noninteractive.bg_stroke);

    let font = theme::mono(11.0);
    let color = visuals.weak_text_color();
    for column in Column::ALL {
        let span = columns.span(column);
        if !span.is_visible() {
            continue;
        }
        let galley = single_line(&painter, column.title(), font.clone(), color, span.width() - CELL_PADDING * 2.0);
        painter.galley(pos2(span.left + CELL_PADDING, rect.center().y - galley.size().y / 2.0), galley, color);
    }

    let mut widths = ColumnWidths::load(ui);
    let mut changed = false;
    // The refs column grows to the right; the trailing columns grow to the left.
    changed |= resize_handle(ui, rect, columns.refs.right, "refs", &mut widths.refs, 1.0);
    changed |= resize_handle(ui, rect, columns.changes.left, "changes", &mut widths.changes, -1.0);
    changed |= resize_handle(ui, rect, columns.author.left, "author", &mut widths.author, -1.0);
    changed |= resize_handle(ui, rect, columns.date.left, "date", &mut widths.date, -1.0);
    changed |= resize_handle(ui, rect, columns.sha.left, "sha", &mut widths.sha, -1.0);
    if changed {
        widths.store(ui);
    }
}

/// A draggable divider at `x`; returns whether `width` changed.
fn resize_handle(ui: &mut Ui, header: Rect, x: f32, key: &str, width: &mut f32, direction: f32) -> bool {
    if *width <= 0.0 {
        return false;
    }
    let rect = Rect::from_center_size(pos2(x, header.center().y), vec2(8.0, header.height()));
    let response = ui.interact(rect, Id::unique(("commit-graph-resize", key)), Sense::drag());
    let stroke = if response.hovered() || response.dragged() {
        ui.visuals().widgets.hovered.fg_stroke
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    };
    ui.painter().line_segment([pos2(x, header.top() + 4.0), pos2(x, header.bottom() - 4.0)], stroke);
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    let delta = response.drag_delta().x * direction;
    if delta == 0.0 {
        return false;
    }
    *width = (*width + delta).clamp(48.0, 480.0);
    true
}

// ----------------------------------------------------------------------------
// Rows

/// Paints the visible rows; returns the range of row positions on screen.
fn rows(
    ui: &mut Ui,
    state: &mut RepoState,
    visible: &[usize],
    columns: &Columns,
    show_graph: bool,
    actions: &mut Vec<Action>,
) -> std::ops::Range<usize> {
    let selected = state.history.selected.as_ref().map(|c| c.id);
    let mut scroll = ScrollArea::vertical().id_salt("history-rows").auto_shrink(false);
    if std::mem::take(&mut state.history.scroll_to_selected)
        && let Some(sel_id) = selected
        && let Some(pos) = visible.iter().position(|&idx| state.history.commits[idx].id == sel_id)
    {
        let target_y = (pos as f32 * ROW_HEIGHT - ui.available_height() * 0.4).max(0.0);
        scroll = scroll.vertical_scroll_offset(target_y);
    }

    let state = &*state;
    let history = &state.history;
    let mut shown = 0..0;
    scroll.show_rows(ui, ROW_HEIGHT, visible.len(), |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        shown = range.clone();
        for &index in &visible[range] {
            let commit = &history.commits[index];
            let row = CommitRow {
                commit,
                graph: show_graph.then(|| &history.graph[index]),
                labels: sorted_labels(history.labels.get(&commit.id), state.head.branch.as_deref()),
                stats: history.stats.get(&commit.id).copied(),
                is_head: state.head.commit == Some(commit.id),
                current_branch: state.head.branch.as_deref(),
                columns,
            };
            let response = row.paint(ui, selected == Some(commit.id));
            if response.clicked() {
                actions.push(Action::SelectCommit(commit.id));
            }
            response.context_menu(|ui| history::commit_menu(ui, commit, state, actions));
        }
    });
    shown
}

/// Current branch first, then local branches, remotes and tags. Remote
/// branches that point at the same commit as a local branch of the same name
/// are folded into it.
fn sorted_labels<'a>(labels: Option<&'a Vec<RefLabel>>, current_branch: Option<&str>) -> Vec<&'a RefLabel> {
    let Some(labels) = labels else { return Vec::new() };
    let has_local = |name: &str| labels.iter().any(|l| l.kind == RefLabelKind::LocalBranch && l.name == name);
    let mut sorted: Vec<&RefLabel> = labels
        .iter()
        .filter(|l| {
            l.kind != RefLabelKind::RemoteBranch
                || !l.name.split_once('/').is_some_and(|(_, branch)| has_local(branch))
        })
        .collect();
    let rank = |l: &RefLabel| match l.kind {
        RefLabelKind::Head => 0,
        RefLabelKind::LocalBranch if Some(l.name.as_str()) == current_branch => 0,
        RefLabelKind::LocalBranch => 1,
        RefLabelKind::RemoteBranch => 2,
        RefLabelKind::Tag => 3,
    };
    sorted.sort_by_key(|l| rank(l));
    sorted
}

struct CommitRow<'a> {
    commit: &'a CommitInfo,
    graph: Option<&'a GraphRow>,
    labels: Vec<&'a RefLabel>,
    stats: Option<CommitStats>,
    is_head: bool,
    current_branch: Option<&'a str>,
    columns: &'a Columns,
}

impl CommitRow<'_> {
    fn paint(&self, ui: &mut Ui, selected: bool) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let painter = ui.painter_at(rect);
        let visuals = ui.visuals();
        if selected {
            painter.rect_filled(rect, 0.0, visuals.selection.bg_fill.gamma_multiply(0.6));
        } else if response.hovered() {
            painter.rect_filled(rect, 0.0, visuals.widgets.hovered.weak_bg_fill);
        }

        let lane_color = self.lane_color();
        if let Some(graph) = self.graph {
            self.paint_lane_highlight(&painter, rect, graph, lane_color, selected);
        }
        self.paint_refs(ui, &painter, rect, lane_color);
        if let Some(graph) = self.graph {
            self.paint_graph(ui, &painter, rect, graph);
        }
        self.paint_text_columns(ui, &painter, rect, selected);

        response.on_hover_text(self.tooltip())
    }

    fn lane_color(&self) -> Color32 {
        match self.graph {
            Some(graph) => theme::lane_color(graph.column),
            None => theme::lane_color(0),
        }
    }

    /// Tinted band from the commit's node to the message column, ending in a
    /// solid bar, so a row's lane is easy to follow across the table.
    fn paint_lane_highlight(&self, painter: &Painter, rect: Rect, graph: &GraphRow, color: Color32, selected: bool) {
        let left = self.columns.lane_x(graph.column);
        let right = self.columns.graph.right;
        if right <= left {
            return;
        }
        let band = Rect::from_min_max(pos2(left, rect.top() + 1.0), pos2(right, rect.bottom() - 1.0));
        let strength = if selected { 0.35 } else { 0.18 };
        painter.add(horizontal_gradient(band, color.gamma_multiply(0.02), color.gamma_multiply(strength)));
        let bar = Rect::from_min_max(pos2(right - 3.0, band.top()), pos2(right, band.bottom()));
        painter.rect_filled(bar, 0.0, color);
    }

    fn paint_refs(&self, ui: &Ui, painter: &Painter, rect: Rect, lane_color: Color32) {
        let Some(first) = self.labels.first() else { return };
        let span = self.columns.refs;
        let cell = span.rect(rect).shrink2(vec2(CELL_PADDING / 2.0, 3.0));
        let more = self.labels.len() - 1;
        let counter = (more > 0).then(|| format!("+{more}"));
        let counter_width = counter.as_ref().map_or(0.0, |text| text.len() as f32 * 7.0 + 10.0);

        let pill_color = theme::darken(lane_color, if ui.visuals().dark_mode { 0.75 } else { 0.9 });
        let pill_max = Rect::from_min_max(cell.min, pos2(cell.right() - counter_width, cell.bottom()));
        let pill_right = paint_ref_pill(painter, first, pill_max, pill_color, self.is_current(first));
        let mut connector_start = pill_right;
        if let Some(text) = counter {
            let badge = Rect::from_min_max(pos2(pill_right + 3.0, cell.top()), pos2(pill_right + counter_width, cell.bottom()));
            painter.rect_filled(badge, CornerRadius::same(4), pill_color);
            painter.text(badge.center(), Align2::CENTER_CENTER, text, FontId::proportional(11.5), Color32::WHITE);
            connector_start = badge.right();
        }

        // Faint line from the label to its commit's node.
        if let Some(graph) = self.graph {
            let y = rect.center().y;
            let stroke = Stroke::new(1.0, lane_color.gamma_multiply(0.5));
            painter.line_segment([pos2(connector_start, y), pos2(self.columns.lane_x(graph.column), y)], stroke);
        }
    }

    fn is_current(&self, label: &RefLabel) -> bool {
        match label.kind {
            RefLabelKind::Head => true,
            RefLabelKind::LocalBranch => Some(label.name.as_str()) == self.current_branch,
            _ => false,
        }
    }

    fn paint_graph(&self, ui: &Ui, painter: &Painter, rect: Rect, graph: &GraphRow) {
        let painter = painter.with_clip_rect(self.columns.graph.rect(rect).intersect(painter.clip_rect()));
        let (top, mid, bottom) = (rect.top(), rect.center().y, rect.bottom());
        let node_x = self.columns.lane_x(graph.column);
        for edge in &graph.upper {
            self.paint_edge(&painter, edge, top, mid);
        }
        for edge in &graph.lower {
            self.paint_edge(&painter, edge, bottom, mid);
        }
        self.paint_node(ui, &painter, pos2(node_x, mid), theme::lane_color(graph.column));
    }

    /// A vertical lane segment, or a lane that bends into the row's middle
    /// with a rounded corner and runs horizontally to the other column.
    fn paint_edge(&self, painter: &Painter, edge: &Edge, far_y: f32, mid: f32) {
        let stroke = Stroke::new(EDGE_WIDTH, theme::lane_color(edge.color_lane));
        // Upper edges come down from `from`; lower edges go down into `to`.
        let (lane, other) = if far_y < mid { (edge.from, edge.to) } else { (edge.to, edge.from) };
        let lane_x = self.columns.lane_x(lane);
        if lane == other {
            painter.line_segment([pos2(lane_x, far_y), pos2(lane_x, mid)], stroke);
        } else {
            let points = elbow(pos2(lane_x, far_y), pos2(self.columns.lane_x(other), mid));
            painter.add(Shape::line(points, stroke));
        }
    }

    fn paint_node(&self, ui: &Ui, painter: &Painter, center: Pos2, lane_color: Color32) {
        let background = ui.visuals().panel_fill;
        if self.commit.parents.len() > 1 {
            painter.circle(center, MERGE_NODE_RADIUS, lane_color, Stroke::new(1.5, background));
            return;
        }
        if self.is_head {
            painter.circle_stroke(center, NODE_RADIUS + 3.0, Stroke::new(1.5, lane_color.gamma_multiply(0.6)));
        }
        painter.circle_filled(center, NODE_RADIUS, theme::avatar_color(&self.commit.author_email));
        painter.text(center, Align2::CENTER_CENTER, initials(&self.commit.author_name), FontId::proportional(8.5), Color32::WHITE);
        painter.circle_stroke(center, NODE_RADIUS, Stroke::new(2.0, lane_color));
    }

    fn paint_text_columns(&self, ui: &Ui, painter: &Painter, rect: Rect, selected: bool) {
        let visuals = ui.visuals();
        let text_color = if selected { visuals.strong_text_color() } else { visuals.text_color() };
        let weak = visuals.weak_text_color();
        let font = FontId::proportional(13.0);

        paint_cell_text(painter, self.columns.message, rect, &self.commit.summary, font.clone(), text_color);
        if self.columns.changes.is_visible() {
            self.paint_changes(ui, painter, rect);
        }
        if self.columns.author.is_visible() {
            paint_cell_text(painter, self.columns.author, rect, &self.commit.author_name, font.clone(), weak);
        }
        paint_cell_text(painter, self.columns.date, rect, &theme::relative_time(self.commit.time), FontId::proportional(12.5), weak);
        paint_cell_text(painter, self.columns.sha, rect, &self.commit.short_id, theme::mono(12.0), weak);
    }

    /// File count plus a bar whose length grows with the number of changed
    /// lines (log scale), split into insertions (green) and deletions (red).
    fn paint_changes(&self, ui: &Ui, painter: &Painter, rect: Rect) {
        let span = self.columns.changes;
        let y = rect.center().y;
        let weak = ui.visuals().weak_text_color();
        let icon_rect = Rect::from_center_size(pos2(span.left + CELL_PADDING + 6.0, y), vec2(13.0, 13.0));
        icons::paint(painter, icon_rect, Icon::File, weak);

        let Some(stats) = self.stats else {
            painter.text(pos2(icon_rect.right() + 6.0, y), Align2::LEFT_CENTER, "…", FontId::proportional(12.0), weak);
            return;
        };
        painter.text(pos2(icon_rect.right() + 6.0, y), Align2::LEFT_CENTER, stats.files.to_string(), FontId::proportional(12.5), weak);

        let bar_left = icon_rect.right() + 34.0;
        let bar_max = span.right - CELL_PADDING - bar_left;
        let total = stats.insertions + stats.deletions;
        if bar_max < 8.0 || total == 0 {
            return;
        }
        let scale = ((total as f32).ln_1p() / FULL_BAR_LINES.ln_1p()).clamp(0.08, 1.0);
        let length = bar_max * scale;
        let added = length * stats.insertions as f32 / total as f32;
        let colors = theme::diff_colors(ui.visuals());
        let bar = Rect::from_min_size(pos2(bar_left, y - 3.5), vec2(length, 7.0));
        painter.rect_filled(bar, CornerRadius::same(3), colors.removed_text.gamma_multiply(0.8));
        if added > 0.0 {
            let green = Rect::from_min_size(bar.min, vec2(added, bar.height()));
            painter.rect_filled(green, CornerRadius::same(3), colors.added_text.gamma_multiply(0.8));
        }
    }

    fn tooltip(&self) -> String {
        let stats = self.stats.map_or_else(String::new, |s| {
            format!("\n{} files changed, +{} −{}", s.files, s.insertions, s.deletions)
        });
        let refs = if self.labels.is_empty() {
            String::new()
        } else {
            let names: Vec<&str> = self.labels.iter().map(|l| l.name.as_str()).collect();
            format!("\n{}", names.join(", "))
        };
        format!(
            "{}\n\n{} <{}>\n{}{stats}{refs}",
            self.commit.message.trim(),
            self.commit.author_name,
            self.commit.author_email,
            theme::full_date(self.commit.time),
        )
    }
}

// ----------------------------------------------------------------------------
// Painting helpers

/// Paints a coloured label pill inside `bounds`; returns its right edge.
fn paint_ref_pill(painter: &Painter, label: &RefLabel, bounds: Rect, fill: Color32, is_current: bool) -> f32 {
    let icon_size = 12.0;
    let text_left = bounds.left() + 6.0 + icon_size + 4.0;
    let galley = single_line(painter, &label.name, FontId::proportional(12.0), Color32::WHITE, bounds.right() - text_left - 6.0);
    let rect = Rect::from_min_max(bounds.min, pos2(text_left + galley.size().x + 6.0, bounds.bottom()));
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    if is_current {
        painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Inside);
    }
    let icon = if label.kind == RefLabelKind::Tag { Icon::Tag } else { Icon::Branch };
    let icon_rect = Rect::from_center_size(pos2(bounds.left() + 6.0 + icon_size / 2.0, rect.center().y), vec2(icon_size, icon_size));
    icons::paint(painter, icon_rect, icon, Color32::WHITE);
    painter.galley(pos2(text_left, rect.center().y - galley.size().y / 2.0), galley, Color32::WHITE);
    rect.right()
}

fn paint_cell_text(painter: &Painter, span: Span, row: Rect, text: &str, font: FontId, color: Color32) {
    let galley = single_line(painter, text, font, color, span.width() - CELL_PADDING * 2.0);
    painter.galley(pos2(span.left + CELL_PADDING, row.center().y - galley.size().y / 2.0), galley, color);
}

/// Lays out `text` on one line, ending in "…" if it is wider than `max_width`.
fn single_line(painter: &Painter, text: &str, font: FontId, color: Color32, max_width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(max_width.max(0.0));
    painter.layout_job(job)
}

/// Points for a lane that runs vertically from `start` toward `end.y`, then
/// turns with a rounded corner and runs horizontally to `end`.
fn elbow(start: Pos2, end: Pos2) -> Vec<Pos2> {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let radius = CORNER_RADIUS.min(dx.abs()).min(dy.abs());
    let corner_start = pos2(start.x, end.y - dy.signum() * radius);
    let corner_end = pos2(start.x + dx.signum() * radius, end.y);
    let corner = pos2(start.x, end.y);

    let mut points = vec![start, corner_start];
    const STEPS: usize = 6;
    for i in 1..STEPS {
        let t = i as f32 / STEPS as f32;
        // Quadratic Bézier with the sharp corner as its control point.
        let a = corner_start.lerp(corner, t);
        let b = corner.lerp(corner_end, t);
        points.push(a.lerp(b, t));
    }
    points.extend([corner_end, end]);
    points
}

fn horizontal_gradient(rect: Rect, left: Color32, right: Color32) -> Shape {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    Shape::mesh(mesh)
}

/// Up to two initials from an author name, e.g. "Ada Lovelace" → "AL".
fn initials(name: &str) -> String {
    let letters: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    if letters.is_empty() { "?".to_owned() } else { letters }
}
