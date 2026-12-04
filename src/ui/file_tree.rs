//! Changed files shown as a collapsible folder tree, with per-file change
//! counts and an optional "viewed" checkbox. Folders with a single child
//! folder are shown on one row (`src/ui/`), like most code editors.

use std::collections::{BTreeMap, HashSet};

use egui::{Align2, Color32, FontId, Id, Rect, Response, Sense, Ui, pos2, vec2};

use crate::git::{ChangeKind, FileDiff};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;

const ROW_HEIGHT: f32 = 22.0;
const INDENT: f32 = 14.0;
const STATS_WIDTH: f32 = 74.0;
const CHECKBOX_SIZE: f32 = 13.0;

/// What the user did with the tree this frame.
#[derive(Default)]
pub struct TreeResponse {
    pub clicked: Option<usize>,
    pub toggled_viewed: Option<usize>,
}

/// Fills a file row's context menu.
pub type FileMenu<'m> = dyn FnMut(&mut Ui, &FileDiff) + 'm;

pub struct FileTree<'a> {
    id: Id,
    files: &'a [FileDiff],
    selected: Option<usize>,
    viewed: Option<&'a HashSet<String>>,
}

#[derive(Default)]
struct Folder {
    folders: BTreeMap<String, Folder>,
    files: Vec<usize>,
}

impl<'a> FileTree<'a> {
    pub fn new(id_salt: &str, files: &'a [FileDiff]) -> Self {
        Self { id: Id::unique(("file-tree", id_salt)), files, selected: None, viewed: None }
    }

    pub fn selected(mut self, index: usize) -> Self {
        self.selected = Some(index);
        self
    }

    /// Shows a checkbox per file, ticked for paths in `viewed`.
    pub fn viewed(mut self, viewed: &'a HashSet<String>) -> Self {
        self.viewed = Some(viewed);
        self
    }

    pub fn show(self, ui: &mut Ui, menu: &mut FileMenu<'_>) -> TreeResponse {
        let root = self.build();
        let mut response = TreeResponse::default();
        ui.spacing_mut().item_spacing.y = 0.0;
        self.show_folder(ui, &root, "", 0, menu, &mut response);
        response
    }

    fn build(&self) -> Folder {
        let mut root = Folder::default();
        for (index, file) in self.files.iter().enumerate() {
            let mut folder = &mut root;
            let mut parts: Vec<&str> = file.path.split('/').collect();
            parts.pop();
            for part in parts {
                folder = folder.folders.entry(part.to_owned()).or_default();
            }
            folder.files.push(index);
        }
        root
    }

    fn show_folder(
        &self,
        ui: &mut Ui,
        folder: &Folder,
        path: &str,
        depth: usize,
        menu: &mut FileMenu<'_>,
        response: &mut TreeResponse,
    ) {
        for (name, child) in &folder.folders {
            // Merge chains of single-child folders into one row.
            let mut label = name.clone();
            let mut node = child;
            while node.files.is_empty() && node.folders.len() == 1 {
                let (next_name, next) = node.folders.iter().next().expect("one child folder");
                label = format!("{label}/{next_name}");
                node = next;
            }
            let full_path = if path.is_empty() { label.clone() } else { format!("{path}/{label}") };
            let open_id = self.id.with(&full_path);
            let mut open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(true);
            if self.folder_row(ui, &label, depth, open).clicked() {
                open = !open;
                ui.data_mut(|d| d.insert_temp(open_id, open));
            }
            if open {
                self.show_folder(ui, node, &full_path, depth + 1, menu, response);
            }
        }
        for &index in &folder.files {
            self.file_row(ui, index, depth, menu, response);
        }
    }

    fn folder_row(&self, ui: &mut Ui, label: &str, depth: usize, open: bool) -> Response {
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
        }
        let weak = ui.visuals().weak_text_color();
        let x = rect.left() + 4.0 + depth as f32 * INDENT;
        let chevron = if open { Icon::ChevronDown } else { Icon::ChevronRight };
        icons::paint(painter, Rect::from_center_size(pos2(x + 5.0, rect.center().y), vec2(10.0, 10.0)), chevron, weak);
        icons::paint(painter, Rect::from_center_size(pos2(x + 20.0, rect.center().y), vec2(14.0, 14.0)), Icon::Folder, weak);
        painter.text(pos2(x + 31.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(13.0), ui.visuals().text_color());
        response
    }

    fn file_row(&self, ui: &mut Ui, index: usize, depth: usize, menu: &mut FileMenu<'_>, response: &mut TreeResponse) {
        let file = &self.files[index];
        let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
        let selected = self.selected == Some(index);
        let visuals = ui.visuals();
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, 3.0, visuals.selection.bg_fill);
        } else if row.hovered() {
            painter.rect_filled(rect, 3.0, visuals.widgets.hovered.weak_bg_fill);
        }

        let is_viewed = self.viewed.is_some_and(|v| v.contains(&file.path));
        let kind_color = theme::change_kind_color(file.kind, visuals);
        let x = rect.left() + 18.0 + depth as f32 * INDENT;
        icons::paint(painter, Rect::from_center_size(pos2(x + 6.0, rect.center().y), vec2(13.0, 13.0)), Icon::File, kind_color);

        let name = file.path.rsplit('/').next().unwrap_or(&file.path);
        let right_reserved = STATS_WIDTH + if self.viewed.is_some() { CHECKBOX_SIZE + 10.0 } else { 0.0 };
        let name_color = if is_viewed { visuals.weak_text_color() } else if selected { visuals.strong_text_color() } else { visuals.text_color() };
        let name_rect = Rect::from_min_max(pos2(x + 17.0, rect.top()), pos2(rect.right() - right_reserved, rect.bottom()));
        painter.with_clip_rect(name_rect).text(
            pos2(name_rect.left(), rect.center().y),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(13.0),
            name_color,
        );

        self.paint_stats(ui, file, rect, right_reserved);
        let mut toggled = false;
        if self.viewed.is_some() {
            let box_rect = Rect::from_center_size(pos2(rect.right() - CHECKBOX_SIZE / 2.0 - 6.0, rect.center().y), vec2(CHECKBOX_SIZE, CHECKBOX_SIZE));
            let box_response = ui.interact(box_rect, self.id.with(("viewed", index)), Sense::click());
            paint_checkbox(ui, box_rect, is_viewed, box_response.hovered());
            toggled = box_response.clicked();
            box_response.on_hover_text("Mark as viewed (v)");
        }

        let row = row.on_hover_text(format!("{} — {}", file.kind.description(), file.path));
        if toggled {
            response.toggled_viewed = Some(index);
        } else if row.clicked() {
            response.clicked = Some(index);
        }
        row.context_menu(|ui| menu(ui, file));
    }

    fn paint_stats(&self, ui: &Ui, file: &FileDiff, rect: Rect, right_reserved: f32) {
        if file.kind == ChangeKind::Renamed && file.additions + file.deletions == 0 {
            return;
        }
        let colors = theme::diff_colors(ui.visuals());
        let font = FontId::monospace(11.0);
        let right = rect.right() - right_reserved + STATS_WIDTH - 4.0;
        let removed = format!("−{}", file.deletions);
        let removed_rect = ui.painter().text(pos2(right, rect.center().y), Align2::RIGHT_CENTER, removed, font.clone(), colors.removed_text);
        ui.painter().text(
            pos2(removed_rect.left() - 5.0, rect.center().y),
            Align2::RIGHT_CENTER,
            format!("+{}", file.additions),
            font,
            colors.added_text,
        );
    }
}

/// A small painted checkbox, so it fits inside custom-painted rows.
pub fn paint_checkbox(ui: &Ui, rect: Rect, checked: bool, hovered: bool) {
    let visuals = ui.visuals();
    let stroke_color = if hovered { visuals.strong_text_color() } else { visuals.weak_text_color() };
    if checked {
        let fill = visuals.selection.bg_fill;
        ui.painter().rect_filled(rect, 3.0, fill);
        icons::paint(ui.painter(), rect.shrink(1.5), Icon::Check, Color32::WHITE);
    } else {
        ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(1.2, stroke_color), egui::StrokeKind::Inside);
    }
}
