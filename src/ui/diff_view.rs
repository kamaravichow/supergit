//! Renders a [`FileDiff`] in unified or side-by-side form.
//!
//! Rows are painted directly and only the visible ones are drawn, so very
//! large diffs scroll smoothly.

use egui::{Align2, Color32, FontId, Rect, RichText, ScrollArea, Sense, Ui, pos2, vec2};

use crate::actions::Action;
use crate::git::diff::{DiffLine, Hunk, LineKind, SplitRow, split_rows};
use crate::git::FileDiff;
use crate::settings::DiffMode;
use crate::ui::theme::{self, DiffColors};

const FONT_SIZE: f32 = 12.5;
const ROW_HEIGHT: f32 = 20.0;
const TEXT_PADDING: f32 = 6.0;

/// Which per-hunk buttons to offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HunkControls {
    None,
    /// Working-tree changes: stage, and discard when the file is tracked.
    Unstaged { can_discard: bool },
    /// Index changes: unstage.
    Staged,
}

enum Row<'a> {
    HunkHeader(&'a Hunk),
    Line(&'a DiffLine),
    Split(SplitRow<'a>),
}

/// Measurements shared by every row of one frame.
struct Metrics {
    font: FontId,
    gutter_width: f32,
    text_width: f32,
}

pub fn show(
    ui: &mut Ui,
    file: &FileDiff,
    mode: DiffMode,
    controls: HunkControls,
    actions: &mut Vec<Action>,
) {
    file_header(ui, file);
    ui.separator();

    if file.is_binary {
        ui.centered_and_justified(|ui| ui.weak("Binary file — no text diff to show"));
        return;
    }
    if file.hunks.is_empty() {
        let note = if file.old_path.is_some() { "File renamed without changes" } else { "No changes" };
        ui.centered_and_justified(|ui| ui.weak(note));
        return;
    }

    let rows = build_rows(file, mode);
    let metrics = measure(ui, file);
    let colors = theme::diff_colors(ui.visuals());

    ScrollArea::both()
        .id_salt(format!("diff:{}", file.path))
        .auto_shrink(false)
        .show_rows(ui, ROW_HEIGHT, rows.len(), |ui, range| {
            let visible_width = ui.clip_rect().width();
            let content_width = match mode {
                DiffMode::Unified => 2.0 * metrics.gutter_width + metrics.text_width,
                DiffMode::SideBySide => 2.0 * (metrics.gutter_width + metrics.text_width),
            };
            let row_width = content_width.max(visible_width);
            ui.spacing_mut().item_spacing.y = 0.0;

            for row in &rows[range] {
                match row {
                    Row::HunkHeader(hunk) => {
                        hunk_header_row(ui, hunk, &file.path, row_width, &metrics, &colors, controls, actions)
                    }
                    Row::Line(line) => unified_row(ui, line, row_width, &metrics, &colors, actions),
                    Row::Split(pair) => split_row(ui, *pair, row_width, &metrics, &colors, actions),
                }
            }
        });
}

fn file_header(ui: &mut Ui, file: &FileDiff) {
    ui.horizontal(|ui| {
        let color = theme::change_kind_color(file.kind, ui.visuals());
        ui.label(RichText::new(file.kind.letter()).strong().color(color));
        match &file.old_path {
            Some(old) => ui.label(RichText::new(format!("{old} → {}", file.path)).strong()),
            None => ui.label(RichText::new(&file.path).strong()),
        };
        let colors = theme::diff_colors(ui.visuals());
        ui.label(RichText::new(format!("+{}", file.additions)).color(colors.added_text));
        ui.label(RichText::new(format!("-{}", file.deletions)).color(colors.removed_text));
    });
}

fn build_rows(file: &FileDiff, mode: DiffMode) -> Vec<Row<'_>> {
    let mut rows = Vec::new();
    for hunk in &file.hunks {
        rows.push(Row::HunkHeader(hunk));
        match mode {
            DiffMode::Unified => rows.extend(hunk.lines.iter().map(Row::Line)),
            DiffMode::SideBySide => rows.extend(split_rows(hunk).into_iter().map(Row::Split)),
        }
    }
    rows
}

fn measure(ui: &Ui, file: &FileDiff) -> Metrics {
    let font = theme::mono(FONT_SIZE);
    let char_width = ui.ctx().fonts_mut(|f| f.glyph_width(&font, '0'));
    let largest_line_no = file
        .hunks
        .iter()
        .flat_map(|h| &h.lines)
        .filter_map(|l| l.new_no.max(l.old_no))
        .max()
        .unwrap_or(1);
    let digits = largest_line_no.to_string().len().max(3) as f32;
    let longest = file
        .hunks
        .iter()
        .flat_map(|h| h.lines.iter().map(|l| l.content.chars().count()).chain([h.header.len()]))
        .max()
        .unwrap_or(0) as f32;
    Metrics {
        font,
        gutter_width: digits * char_width + 2.0 * TEXT_PADDING,
        text_width: (longest + 2.0) * char_width + 2.0 * TEXT_PADDING,
    }
}

#[allow(clippy::too_many_arguments)]
fn hunk_header_row(
    ui: &mut Ui,
    hunk: &Hunk,
    path: &str,
    width: f32,
    metrics: &Metrics,
    colors: &DiffColors,
    controls: HunkControls,
    actions: &mut Vec<Action>,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, colors.hunk_bg);
    ui.painter().text(
        pos2(rect.left() + TEXT_PADDING, rect.center().y),
        Align2::LEFT_CENTER,
        &hunk.header,
        metrics.font.clone(),
        colors.hunk_text,
    );

    // Buttons stay pinned to the visible right edge while scrolling sideways.
    let mut right = ui.clip_rect().right() - TEXT_PADDING;
    let small_font = egui::TextStyle::Small.resolve(ui.style());
    let padding = ui.spacing().button_padding.x;
    let mut button = |ui: &mut Ui, label: &str, tooltip: &str| {
        let text_width = ui.painter().layout_no_wrap(label.to_owned(), small_font.clone(), Color32::WHITE).size().x;
        let button_width = text_width + 2.0 * padding + 4.0;
        let slot = Rect::from_min_max(pos2(right - button_width, rect.top() + 1.0), pos2(right, rect.bottom() - 1.0));
        right -= button_width + 4.0;
        ui.put(slot, egui::Button::new(RichText::new(label).small())).on_hover_text(tooltip).clicked()
    };

    match controls {
        HunkControls::None => {}
        HunkControls::Staged => {
            if button(ui, "Unstage hunk", "Move this hunk back to unstaged changes") {
                actions.push(Action::UnstageHunk(path.to_owned(), hunk.id));
            }
        }
        HunkControls::Unstaged { can_discard } => {
            if button(ui, "Stage hunk", "Stage only this hunk") {
                actions.push(Action::StageHunk(path.to_owned(), hunk.id));
            }
            if can_discard && button(ui, "Discard hunk", "Throw away the changes in this hunk") {
                actions.push(Action::DiscardHunk(path.to_owned(), hunk.id));
            }
        }
    }
}

fn unified_row(
    ui: &mut Ui,
    line: &DiffLine,
    width: f32,
    metrics: &Metrics,
    colors: &DiffColors,
    actions: &mut Vec<Action>,
) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::click());
    let painter = ui.painter();
    if let Some(bg) = line_background(line.kind, colors) {
        painter.rect_filled(rect, 0.0, bg);
    }

    let mut x = rect.left();
    paint_line_number(ui, line.old_no, x, rect, metrics, colors);
    x += metrics.gutter_width;
    paint_line_number(ui, line.new_no, x, rect, metrics, colors);
    x += metrics.gutter_width;

    let sign = match line.kind {
        LineKind::Added => "+",
        LineKind::Removed => "-",
        _ => " ",
    };
    let text = format!("{sign}{}", line.content);
    ui.painter().text(
        pos2(x + TEXT_PADDING, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        metrics.font.clone(),
        line_text_color(ui, line.kind, colors),
    );
    copy_menu(&response, &line.content, actions);
}

fn split_row(
    ui: &mut Ui,
    pair: SplitRow<'_>,
    width: f32,
    metrics: &Metrics,
    colors: &DiffColors,
    actions: &mut Vec<Action>,
) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::click());
    let half = rect.width() / 2.0;
    let left = Rect::from_min_size(rect.min, vec2(half, rect.height()));
    let right = Rect::from_min_size(pos2(rect.left() + half, rect.top()), vec2(half, rect.height()));

    paint_split_side(ui, pair.left, left, true, metrics, colors);
    paint_split_side(ui, pair.right, right, false, metrics, colors);
    ui.painter().vline(right.left(), rect.y_range(), ui.visuals().widgets.noninteractive.bg_stroke);

    let copied = pair.right.or(pair.left).map(|l| l.content.as_str()).unwrap_or_default();
    copy_menu(&response, copied, actions);
}

fn paint_split_side(
    ui: &Ui,
    line: Option<&DiffLine>,
    rect: Rect,
    is_old_side: bool,
    metrics: &Metrics,
    colors: &DiffColors,
) {
    let Some(line) = line else {
        ui.painter().rect_filled(rect, 0.0, colors.empty_bg);
        return;
    };
    // Context lines appear on both sides; only colour the relevant change.
    let kind = match (line.kind, is_old_side) {
        (LineKind::Added, true) | (LineKind::Removed, false) => LineKind::Context,
        (kind, _) => kind,
    };
    if let Some(bg) = line_background(kind, colors) {
        ui.painter().rect_filled(rect, 0.0, bg);
    }
    let number = if is_old_side { line.old_no } else { line.new_no };
    paint_line_number(ui, number, rect.left(), rect, metrics, colors);
    let text_rect = Rect::from_min_max(pos2(rect.left() + metrics.gutter_width, rect.top()), rect.max);
    ui.painter().with_clip_rect(text_rect.intersect(ui.clip_rect())).text(
        pos2(text_rect.left() + TEXT_PADDING, rect.center().y),
        Align2::LEFT_CENTER,
        &line.content,
        metrics.font.clone(),
        line_text_color(ui, kind, colors),
    );
}

fn paint_line_number(ui: &Ui, number: Option<u32>, x: f32, rect: Rect, metrics: &Metrics, colors: &DiffColors) {
    if let Some(n) = number {
        ui.painter().text(
            pos2(x + metrics.gutter_width - TEXT_PADDING, rect.center().y),
            Align2::RIGHT_CENTER,
            n.to_string(),
            metrics.font.clone(),
            colors.gutter_text,
        );
    }
}

fn line_background(kind: LineKind, colors: &DiffColors) -> Option<Color32> {
    match kind {
        LineKind::Added => Some(colors.added_bg),
        LineKind::Removed => Some(colors.removed_bg),
        _ => None,
    }
}

fn line_text_color(ui: &Ui, kind: LineKind, colors: &DiffColors) -> Color32 {
    match kind {
        LineKind::Added => colors.added_text,
        LineKind::Removed => colors.removed_text,
        LineKind::Meta => colors.meta_text,
        LineKind::Context => ui.visuals().text_color(),
    }
}

fn copy_menu(response: &egui::Response, text: &str, actions: &mut Vec<Action>) {
    response.context_menu(|ui| {
        if ui.button("Copy line").clicked() {
            actions.push(Action::CopyText(text.to_owned()));
            ui.close();
        }
    });
}
