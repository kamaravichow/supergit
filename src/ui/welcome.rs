//! Shown when no repository is open: open, create, clone, or pick a recent one.

use std::path::PathBuf;

use egui::{RichText, Ui};

use crate::actions::Action;
use crate::ui::dialogs::Dialog;
use crate::ui::icons::{self, Icon};

pub fn show(ui: &mut Ui, recent: &[PathBuf], allow_keyboard: bool, actions: &mut Vec<Action>) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.12);
        ui.label(RichText::new("SuperGit").size(34.0).strong());
        ui.weak("A fast Git client written in Rust");
        ui.add_space(24.0);

        let size = egui::vec2(260.0, 36.0);
        if icons::button_min_size(ui, Icon::FolderOpen, "Open repository…", size).clicked() {
            actions.push(Action::PickRepositoryFolder);
        }
        if icons::button_min_size(ui, Icon::Clone, "Clone repository…", size).clicked() {
            actions.push(Action::ShowDialog(Dialog::clone_repository()));
        }
        if icons::button_min_size(ui, Icon::Plus, "New repository…", size).clicked() {
            actions.push(Action::PickFolderToInit);
        }

        if recent.is_empty() {
            return;
        }
        ui.add_space(28.0);
        ui.label(RichText::new("Recent").strong());
        ui.add_space(4.0);

        let digit_keys = [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
            egui::Key::Num8,
            egui::Key::Num9,
        ];
        if allow_keyboard && !ui.ctx().egui_wants_keyboard_input() {
            for (idx, &key) in digit_keys.iter().enumerate() {
                if let Some(path) = recent.get(idx)
                    && path.exists()
                    && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))
                {
                    actions.push(Action::OpenRepository(path.clone()));
                }
            }
        }

        for (idx, path) in recent.iter().enumerate() {
            let exists = path.exists();
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let prefix = if idx < 9 { format!("{}   ", idx + 1) } else { String::new() };
            let text = RichText::new(format!("{prefix}{name}   {}", path.display()));
            let text = if exists { text } else { text.strikethrough().weak() };
            let response = ui
                .add(egui::Button::new(text).frame(false))
                .on_hover_text(if exists {
                    if idx < 9 { "Open (or press number key)" } else { "Open" }
                } else {
                    "Folder no longer exists"
                });
            if response.clicked() && exists {
                actions.push(Action::OpenRepository(path.clone()));
            }
            response.context_menu(|ui| {
                if ui.button("Remove from list").clicked() {
                    actions.push(Action::ForgetRecent(path.clone()));
                    ui.close();
                }
            });
        }
    });
}
