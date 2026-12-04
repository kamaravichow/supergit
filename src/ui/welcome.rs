//! Shown when no repository is open: open, create, clone, or pick a recent one.

use std::path::PathBuf;

use egui::{RichText, Ui};

use crate::actions::Action;
use crate::ui::dialogs::Dialog;

pub fn show(ui: &mut Ui, recent: &[PathBuf], actions: &mut Vec<Action>) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.12);
        ui.label(RichText::new("SuperGit").size(34.0).strong());
        ui.weak("A fast Git client written in Rust");
        ui.add_space(24.0);

        let size = egui::vec2(260.0, 34.0);
        if ui.add(egui::Button::new("📂  Open repository…").min_size(size)).clicked() {
            actions.push(Action::PickRepositoryFolder);
        }
        if ui.add(egui::Button::new("⬇  Clone repository…").min_size(size)).clicked() {
            actions.push(Action::ShowDialog(Dialog::clone_repository()));
        }
        if ui.add(egui::Button::new("✚  New repository…").min_size(size)).clicked() {
            actions.push(Action::PickFolderToInit);
        }

        if recent.is_empty() {
            return;
        }
        ui.add_space(28.0);
        ui.label(RichText::new("Recent").strong());
        ui.add_space(4.0);
        for path in recent {
            let exists = path.exists();
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let text = RichText::new(format!("{name}   {}", path.display()));
            let text = if exists { text } else { text.strikethrough().weak() };
            let response = ui
                .add(egui::Button::new(text).frame(false))
                .on_hover_text(if exists { "Open" } else { "Folder no longer exists" });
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
