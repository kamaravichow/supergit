//! The "Code Map" view: every tracked file grouped by folder, with arrows for
//! imports between files. Select a file to see what it depends on, what
//! depends on it, and when it last changed.

mod canvas;
mod layout;

use std::path::Path;

use egui::{Color32, Key, Modifiers, RichText, ScrollArea, Sense, TextEdit, Ui, vec2};

use crate::actions::Action;
use crate::codemap::{CodeMap, FileCategory};
use crate::state::{CodeMapState, RepoState};
use crate::ui::icons::{self, Icon};
use crate::ui::theme;
use layout::MapLayout;

pub fn show(ui: &mut Ui, state: &mut RepoState, actions: &mut Vec<Action>) {
    let git_dir = state.repo.git_dir().to_path_buf();
    let workdir = state.repo.workdir().to_path_buf();
    let code_map = &mut state.code_map;
    code_map.ensure_scanned(&git_dir);
    code_map.poll();
    if code_map.is_scanning() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }

    toolbar(ui, code_map, &git_dir);
    ui.separator();

    let Some(map) = code_map.map.take() else {
        let note = match &code_map.error {
            Some(error) => format!("Could not build the map: {error}"),
            None => "Reading files and their imports…".to_owned(),
        };
        ui.centered_and_justified(|ui| ui.weak(note));
        return;
    };
    if let Some(index) = code_map.view.search_focus
        && let Some(file) = map.files.get(index)
    {
        code_map.view.collapsed.remove(&file.dir);
    }
    let layout = MapLayout::compute(&map, code_map);
    if let Some(index) = code_map.view.search_focus.take() {
        if code_map.view.selected != Some(index)
            && let Some(file) = map.files.get(index)
        {
            code_map.select(Some((index, &file.path)), &workdir);
        }
        code_map.view.center_on = layout.file_anchor(index).map(|r| r.center());
    }

    egui::Panel::left("map-folders")
        .resizable(true)
        .default_size(230.0)
        .size_range(170.0..=420.0)
        .show(ui, |ui| folder_panel(ui, &map, &layout, code_map));
    if let Some(selected) = code_map.view.selected {
        egui::Panel::right("map-details")
            .resizable(true)
            .default_size(300.0)
            .size_range(220.0..=480.0)
            .show(ui, |ui| details_panel(ui, &map, selected, code_map, &workdir, actions));
    }
    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
        let events = canvas::show(ui, &map, &layout, code_map);
        apply_canvas_events(events, &map, code_map, &workdir);
    });
    code_map.map = Some(map);
}

fn apply_canvas_events(events: canvas::CanvasEvents, map: &CodeMap, code_map: &mut CodeMapState, workdir: &Path) {
    if let Some(dir) = events.toggled_group
        && !code_map.view.collapsed.remove(&dir)
    {
        code_map.view.collapsed.insert(dir);
    }
    if let Some(file) = events.clicked_file {
        let toggled_off = code_map.view.selected == Some(file);
        let target = (!toggled_off).then(|| (file, map.files[file].path.as_str()));
        code_map.select(target, workdir);
    } else if events.clicked_empty {
        code_map.select(None, workdir);
    }
}

fn toolbar(ui: &mut Ui, code_map: &mut CodeMapState, git_dir: &Path) {
    ui.horizontal(|ui| {
        icons::inline(ui, Icon::Search, 14.0, ui.visuals().weak_text_color());
        let search = ui.add(TextEdit::singleline(&mut code_map.view.search).hint_text("Find a file…").desired_width(220.0));
        if search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            focus_first_match(code_map);
        }
        if search.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            code_map.view.search.clear();
        }
        ui.separator();
        legend(ui, code_map);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if code_map.is_scanning() {
                ui.spinner();
            } else if icons::icon_button(ui, Icon::Refresh).on_hover_text("Scan files again").clicked() {
                code_map.rescan(git_dir);
            }
            if ui.button("Fit").on_hover_text("Show the whole map").clicked() {
                code_map.view.fit_requested = true;
            }
            let Some(map) = &code_map.map else { return };
            if ui.button("Collapse all").clicked() {
                code_map.view.collapsed = map.files.iter().map(|f| f.dir.clone()).collect();
                code_map.view.fit_requested = true;
            }
            if ui.button("Expand all").clicked() {
                code_map.view.collapsed.clear();
                code_map.view.fit_requested = true;
            }
            let mut info = format!("{} files · {} links", map.files.len(), map.edges.len());
            if map.omitted > 0 {
                info.push_str(&format!(" · {} not shown", map.omitted));
            }
            ui.weak(info);
        });
    });
}

/// Category toggles that double as the colour legend.
fn legend(ui: &mut Ui, code_map: &mut CodeMapState) {
    for category in FileCategory::ALL {
        let hidden = code_map.view.hidden.contains(&category);
        let color = canvas::category_color(category);
        let (rect, response) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::click());
        let stroke = egui::Stroke::new(1.5, color);
        if hidden {
            ui.painter().rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Inside);
        } else {
            ui.painter().rect(rect, 2.0, color.gamma_multiply(0.35), stroke, egui::StrokeKind::Inside);
        }
        let label = ui.add(egui::Label::new(RichText::new(category.label()).color(if hidden {
            ui.visuals().weak_text_color()
        } else {
            ui.visuals().text_color()
        })).sense(Sense::click()));
        if response.clicked() || label.on_hover_text("Show or hide these files").clicked() {
            if hidden {
                code_map.view.hidden.remove(&category);
            } else {
                code_map.view.hidden.insert(category);
            }
        }
    }
}

fn focus_first_match(code_map: &mut CodeMapState) {
    let needle = code_map.view.search.trim().to_lowercase();
    let Some(map) = &code_map.map else { return };
    let Some(index) = map.files.iter().position(|f| f.path.to_lowercase().contains(&needle)) else { return };
    code_map.view.search_focus = Some(index);
}

fn folder_panel(ui: &mut Ui, map: &CodeMap, layout: &MapLayout, code_map: &mut CodeMapState) {
    let needle = code_map.view.search.trim().to_lowercase();
    ScrollArea::vertical().id_salt("map-folders").auto_shrink(false).show(ui, |ui| {
        if !needle.is_empty() {
            ui.label(RichText::new("Matching files").strong());
            let matches: Vec<usize> = (0..map.files.len()).filter(|&i| map.files[i].path.to_lowercase().contains(&needle)).take(200).collect();
            if matches.is_empty() {
                ui.weak("No files match");
            }
            for index in matches {
                let file = &map.files[index];
                let selected = code_map.view.selected == Some(index);
                if ui.add(egui::Button::selectable(selected, &file.path).truncate()).clicked() {
                    code_map.view.search_focus = Some(index);
                }
            }
            ui.separator();
        }
        ui.label(RichText::new(format!("Folders ({})", layout.groups.len())).strong());
        for group in &layout.groups {
            ui.horizontal(|ui| {
                let collapsed = code_map.view.collapsed.contains(&group.dir);
                let chevron = if collapsed { Icon::ChevronRight } else { Icon::ChevronDown };
                if icons::small_icon_button(ui, chevron).on_hover_text("Fold or unfold").clicked()
                    && !code_map.view.collapsed.remove(&group.dir)
                {
                    code_map.view.collapsed.insert(group.dir.clone());
                }
                let name = if group.dir.is_empty() { "/ (root)".to_owned() } else { format!("{}/", group.dir) };
                let label = format!("{name}  {}", group.files.len());
                if ui.add(egui::Button::selectable(false, label).truncate()).on_hover_text("Show on the map").clicked() {
                    code_map.view.center_on = Some(group.rect.center());
                }
            });
        }
    });
}

fn details_panel(ui: &mut Ui, map: &CodeMap, selected: usize, code_map: &mut CodeMapState, workdir: &Path, actions: &mut Vec<Action>) {
    let Some(file) = map.files.get(selected) else { return };
    let mut jump_to: Option<usize> = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new(&file.name).heading());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icons::small_icon_button(ui, Icon::Close).on_hover_text("Close").clicked() {
                code_map.select(None, workdir);
            }
        });
    });
    ui.weak(&file.path);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let color = canvas::category_color(file.category);
        ui.label(RichText::new(file.category.label()).color(color));
        ui.weak(format!("· {} lines", file.lines));
    });
    ui.add_space(6.0);
    history_section(ui, code_map, &file.path);
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Open file").clicked() {
            actions.push(Action::OpenFile(file.path.clone()));
        }
        if ui.button("Blame").clicked() {
            actions.push(Action::Blame(file.path.clone()));
        }
        if ui.button(crate::ui::changes::reveal_label()).clicked() {
            actions.push(Action::RevealInFileManager(Some(file.path.clone())));
        }
    });
    ui.separator();

    let imports: Vec<usize> = map.edges.iter().filter(|e| e.0 == selected).map(|e| e.1).collect();
    let imported_by: Vec<usize> = map.edges.iter().filter(|e| e.1 == selected).map(|e| e.0).collect();
    ScrollArea::vertical().id_salt("map-links").auto_shrink(false).show(ui, |ui| {
        link_list(ui, map, "Imports", &imports, Color32::from_rgb(46, 196, 170), &mut jump_to);
        ui.add_space(8.0);
        link_list(ui, map, "Imported by", &imported_by, Color32::from_rgb(230, 80, 150), &mut jump_to);
    });
    if let Some(index) = jump_to {
        code_map.view.search_focus = Some(index);
    }
}

fn history_section(ui: &mut Ui, code_map: &CodeMapState, path: &str) {
    match code_map.history.as_ref().filter(|h| h.path == path) {
        None => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.weak("Reading history…");
            });
        }
        Some(history) => {
            match &history.last_commit {
                Some((time, author, summary)) => {
                    ui.label(format!("Last commit {} by {author}", theme::relative_time(*time)));
                    ui.weak(summary);
                }
                None => {
                    ui.weak("Not committed yet");
                }
            }
            if let Some(created) = history.created {
                ui.weak(format!("Created {}", theme::relative_time(created)));
            }
        }
    }
}

fn link_list(ui: &mut Ui, map: &CodeMap, title: &str, files: &[usize], color: Color32, jump_to: &mut Option<usize>) {
    ui.label(RichText::new(format!("{title} ({})", files.len())).strong().color(color));
    if files.is_empty() {
        ui.weak("None");
    }
    for &index in files {
        let file = &map.files[index];
        if ui.add(egui::Button::selectable(false, &file.path).truncate()).clicked() {
            *jump_to = Some(index);
        }
    }
}
