//! Colours, fonts and formatting shared by all views.

use chrono::{Local, TimeZone};
use egui::{Color32, FontId, Visuals};

use crate::git::{ChangeKind, RefLabelKind};

pub struct DiffColors {
    pub added_bg: Color32,
    pub removed_bg: Color32,
    pub added_text: Color32,
    pub removed_text: Color32,
    pub hunk_bg: Color32,
    pub hunk_text: Color32,
    pub meta_text: Color32,
    pub gutter_text: Color32,
    pub empty_bg: Color32,
}

pub fn diff_colors(visuals: &Visuals) -> DiffColors {
    if visuals.dark_mode {
        DiffColors {
            added_bg: Color32::from_rgb(28, 58, 38),
            removed_bg: Color32::from_rgb(72, 32, 36),
            added_text: Color32::from_rgb(140, 220, 150),
            removed_text: Color32::from_rgb(240, 150, 150),
            hunk_bg: Color32::from_rgb(34, 44, 64),
            hunk_text: Color32::from_rgb(140, 170, 230),
            meta_text: Color32::from_rgb(230, 190, 90),
            gutter_text: Color32::from_gray(110),
            empty_bg: Color32::from_gray(30),
        }
    } else {
        DiffColors {
            added_bg: Color32::from_rgb(220, 250, 225),
            removed_bg: Color32::from_rgb(255, 225, 225),
            added_text: Color32::from_rgb(20, 110, 40),
            removed_text: Color32::from_rgb(170, 30, 40),
            hunk_bg: Color32::from_rgb(225, 235, 252),
            hunk_text: Color32::from_rgb(50, 80, 160),
            meta_text: Color32::from_rgb(160, 110, 0),
            gutter_text: Color32::from_gray(150),
            empty_bg: Color32::from_gray(238),
        }
    }
}

pub fn change_kind_color(kind: ChangeKind, visuals: &Visuals) -> Color32 {
    let dark = visuals.dark_mode;
    match kind {
        ChangeKind::Added | ChangeKind::Untracked => {
            if dark { Color32::from_rgb(110, 200, 120) } else { Color32::from_rgb(30, 140, 50) }
        }
        ChangeKind::Deleted => {
            if dark { Color32::from_rgb(235, 110, 110) } else { Color32::from_rgb(190, 40, 40) }
        }
        ChangeKind::Renamed | ChangeKind::TypeChanged => {
            if dark { Color32::from_rgb(120, 170, 240) } else { Color32::from_rgb(40, 90, 190) }
        }
        ChangeKind::Conflicted => Color32::from_rgb(240, 150, 40),
        ChangeKind::Modified => {
            if dark { Color32::from_rgb(230, 190, 90) } else { Color32::from_rgb(170, 120, 0) }
        }
    }
}

pub fn ref_label_color(kind: RefLabelKind) -> Color32 {
    match kind {
        RefLabelKind::Head => Color32::from_rgb(200, 90, 200),
        RefLabelKind::LocalBranch => Color32::from_rgb(60, 140, 90),
        RefLabelKind::RemoteBranch => Color32::from_rgb(70, 110, 170),
        RefLabelKind::Tag => Color32::from_rgb(170, 130, 40),
    }
}

const LANE_COLORS: [Color32; 8] = [
    Color32::from_rgb(80, 160, 240),
    Color32::from_rgb(240, 120, 80),
    Color32::from_rgb(110, 200, 110),
    Color32::from_rgb(200, 110, 220),
    Color32::from_rgb(240, 200, 70),
    Color32::from_rgb(70, 200, 200),
    Color32::from_rgb(240, 100, 150),
    Color32::from_rgb(160, 160, 240),
];

pub fn lane_color(lane: usize) -> Color32 {
    LANE_COLORS[lane % LANE_COLORS.len()]
}

pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

pub fn apply(ctx: &egui::Context, dark_mode: bool) {
    ctx.set_theme(if dark_mode { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 5.0);
        style.spacing.button_padding = egui::vec2(8.0, 3.0);
        style.interaction.tooltip_delay = 0.3;
    });
}

/// "3 hours ago"-style text for recent times, a date for older ones.
pub fn relative_time(seconds: i64) -> String {
    let now = chrono::Utc::now().timestamp();
    let delta = now - seconds;
    match delta {
        d if d < 60 => "just now".to_owned(),
        d if d < 3600 => plural(d / 60, "minute"),
        d if d < 86_400 => plural(d / 3600, "hour"),
        d if d < 86_400 * 30 => plural(d / 86_400, "day"),
        _ => short_date(seconds),
    }
}

fn plural(n: i64, unit: &str) -> String {
    if n == 1 { format!("1 {unit} ago") } else { format!("{n} {unit}s ago") }
}

pub fn short_date(seconds: i64) -> String {
    Local
        .timestamp_opt(seconds, 0)
        .single()
        .map(|t| t.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

pub fn full_date(seconds: i64) -> String {
    Local
        .timestamp_opt(seconds, 0)
        .single()
        .map(|t| t.format("%a %b %e %Y, %H:%M").to_string())
        .unwrap_or_default()
}
