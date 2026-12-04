//! Colours, fonts and formatting shared by all views.

use std::path::Path;
use std::sync::Arc;

use chrono::{Local, TimeZone};
use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, TextStyle, Visuals};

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

/// Lane palette for the commit graph, tuned to read well on both themes.
const LANE_COLORS: [Color32; 10] = [
    Color32::from_rgb(21, 160, 191),
    Color32::from_rgb(56, 132, 247),
    Color32::from_rgb(162, 60, 214),
    Color32::from_rgb(214, 48, 196),
    Color32::from_rgb(230, 40, 125),
    Color32::from_rgb(222, 52, 52),
    Color32::from_rgb(242, 107, 56),
    Color32::from_rgb(236, 196, 52),
    Color32::from_rgb(123, 200, 64),
    Color32::from_rgb(46, 196, 150),
];

pub fn lane_color(lane: usize) -> Color32 {
    LANE_COLORS[lane % LANE_COLORS.len()]
}

/// A stable, muted colour for an author's avatar, derived from their email.
pub fn avatar_color(key: &str) -> Color32 {
    let hue = (fnv1a(key.to_lowercase().as_bytes()) % 360) as f32 / 360.0;
    egui::ecolor::Hsva::new(hue, 0.45, 0.62, 1.0).into()
}

/// Scales a colour's brightness by `factor` (0 = black, 1 = unchanged).
pub fn darken(color: Color32, factor: f32) -> Color32 {
    let scale = |c: u8| (c as f32 * factor).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(scale(color.r()), scale(color.g()), scale(color.b()))
}

fn fnv1a(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5_u32, |hash, &b| (hash ^ b as u32).wrapping_mul(0x0100_0193))
}

pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

/// Loads crisp native system fonts (with egui's bundled fonts as fallback).
pub fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    if let Some(bytes) = load_first_existing(PROPORTIONAL_CANDIDATES) {
        fonts.font_data.insert("system-ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "system-ui".to_owned());
    }

    if let Some(bytes) = load_first_existing(MONOSPACE_CANDIDATES) {
        fonts.font_data.insert("system-mono".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "system-mono".to_owned());
    }

    if let Some(bytes) = load_first_existing(SYMBOL_CANDIDATES) {
        fonts.font_data.insert("system-symbols".to_owned(), Arc::new(FontData::from_owned(bytes)));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let list = fonts.families.entry(family).or_default();
            let pos = usize::from(!list.is_empty());
            list.insert(pos, "system-symbols".to_owned());
        }
    }

    ctx.set_fonts(fonts);
}

#[cfg(target_os = "macos")]
const PROPORTIONAL_CANDIDATES: &[&str] = &[
    "/System/Library/Fonts/SFNS.ttf",
    "/System/Library/Fonts/SFCompact.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
];

#[cfg(target_os = "macos")]
const MONOSPACE_CANDIDATES: &[&str] = &[
    "/System/Library/Fonts/SFNSMono.ttf",
    "/System/Library/Fonts/Monaco.ttf",
];

#[cfg(target_os = "macos")]
const SYMBOL_CANDIDATES: &[&str] = &["/System/Library/Fonts/Apple Symbols.ttf"];

#[cfg(target_os = "windows")]
const PROPORTIONAL_CANDIDATES: &[&str] = &[r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\arial.ttf"];

#[cfg(target_os = "windows")]
const MONOSPACE_CANDIDATES: &[&str] = &[r"C:\Windows\Fonts\consola.ttf", r"C:\Windows\Fonts\lucon.ttf"];

#[cfg(target_os = "windows")]
const SYMBOL_CANDIDATES: &[&str] = &[r"C:\Windows\Fonts\seguisym.ttf"];

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const PROPORTIONAL_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
    "/usr/share/fonts/opentype/inter/Inter-Regular.otf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
];

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const MONOSPACE_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf",
    "/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
    "/usr/share/fonts/truetype/ubuntu/UbuntuMono-R.ttf",
];

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const SYMBOL_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
];

fn load_first_existing(paths: &[&str]) -> Option<Vec<u8>> {
    paths.iter().find_map(|p| std::fs::read(Path::new(p)).ok())
}

/// Formats a primary-modifier shortcut for menus and tooltips (e.g. `⌘O` or `Ctrl+O`).
pub fn cmd_shortcut(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌘{key}")
    } else {
        format!("Ctrl+{key}")
    }
}

/// Formats a Shift + primary-modifier shortcut (e.g. `⇧⌘F` or `Ctrl+Shift+F`).
pub fn shift_cmd_shortcut(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⇧⌘{key}")
    } else {
        format!("Ctrl+Shift+{key}")
    }
}

pub fn apply(ctx: &egui::Context, dark_mode: bool) {
    ctx.set_theme(if dark_mode { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 5.0);
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        style.interaction.tooltip_delay = 0.3;

        style.text_styles.insert(TextStyle::Heading, FontId::proportional(19.0));
        style.text_styles.insert(TextStyle::Body, FontId::proportional(13.5));
        style.text_styles.insert(TextStyle::Button, FontId::proportional(13.0));
        style.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.5));
        style.text_styles.insert(TextStyle::Small, FontId::proportional(11.5));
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
