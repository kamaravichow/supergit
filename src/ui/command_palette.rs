//! Command palette: type a few letters of any command, branch or file and
//! press Enter. Opened with ⌘K / Ctrl+K.

use std::path::PathBuf;

use egui::{Align2, Color32, FontId, Id, Key, Modal, Modifiers, RichText, ScrollArea, Sense, TextEdit, Ui, vec2};

use crate::actions::{Action, View};
use crate::state::RepoState;
use crate::ui::dialogs::Dialog;
use crate::ui::theme;

const MAX_RESULTS: usize = 60;
const ROW_HEIGHT: f32 = 30.0;

pub struct Command {
    pub group: &'static str,
    pub title: String,
    pub hint: String,
    pub actions: Vec<Action>,
}

impl Command {
    fn new(group: &'static str, title: impl Into<String>, actions: Vec<Action>) -> Self {
        Self { group, title: title.into(), hint: String::new(), actions }
    }

    fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }
}

#[derive(Default)]
pub struct Palette {
    query: String,
    selected: usize,
    just_opened: bool,
}

pub enum PaletteOutcome {
    Open,
    Closed,
    Run(Vec<Action>),
}

impl Palette {
    pub fn new() -> Self {
        Self { just_opened: true, ..Default::default() }
    }
}

/// Everything the palette can do right now.
pub fn commands(state: Option<&RepoState>, recent: &[PathBuf]) -> Vec<Command> {
    let mut list = vec![
        Command::new("Repository", "Open repository…", vec![Action::PickRepositoryFolder]).hint(theme::cmd_shortcut("O")),
        Command::new("Repository", "Clone repository…", vec![Action::ShowDialog(Dialog::clone_repository())]),
        Command::new("View", "Toggle dark / light theme", vec![Action::ToggleDarkMode]),
        Command::new("Help", "Keyboard shortcuts", vec![Action::ShowDialog(Dialog::Shortcuts)]).hint("?"),
    ];
    for path in recent {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        list.push(Command::new("Recent", format!("Open {name}"), vec![Action::OpenRepository(path.clone())]).hint(path.display().to_string()));
    }
    if let Some(state) = state {
        list.extend(repository_commands(state));
    }
    list
}

fn repository_commands(state: &RepoState) -> Vec<Command> {
    let mut list: Vec<Command> = View::ALL
        .iter()
        .map(|&view| {
            Command::new("Go to", view.title(), vec![Action::SetView(view)]).hint(theme::cmd_shortcut(view.shortcut_digit()))
        })
        .collect();
    let current = state.head.label();
    list.extend([
        Command::new("Git", "Fetch all remotes", vec![Action::Fetch]).hint(theme::shift_cmd_shortcut("F")),
        Command::new("Git", "Pull", vec![Action::Pull]).hint(theme::shift_cmd_shortcut("L")),
        Command::new("Git", "Push", vec![Action::Push { force: false }]).hint(theme::shift_cmd_shortcut("P")),
        Command::new(
            "Git",
            "New branch…",
            vec![Action::ShowDialog(Dialog::CreateBranch { name: String::new(), start: None, start_label: current.clone(), checkout: true })],
        )
        .hint(theme::cmd_shortcut("N")),
        Command::new("Git", "Stash changes…", vec![Action::ShowDialog(Dialog::Stash { message: String::new(), include_untracked: true })])
            .hint(theme::shift_cmd_shortcut("S")),
        Command::new("Git", "Pop latest stash", vec![Action::StashPop(0)]),
        Command::new("Repository", "Open in terminal", vec![Action::OpenTerminal]),
        Command::new("Repository", "Refresh", vec![Action::Refresh]).hint(theme::cmd_shortcut("R")),
    ]);
    if state.operation.abort_command().is_some() {
        list.push(Command::new("Git", "Abort current operation", vec![Action::AbortOperation]));
        list.push(Command::new("Git", "Continue current operation", vec![Action::ContinueOperation]));
    }

    for conflict in &state.status.conflicted {
        list.push(Command::new(
            "Conflicts",
            format!("Resolve {}", conflict.path),
            vec![Action::SetView(View::Changes), Action::SelectConflict(conflict.path.clone())],
        ));
    }
    for branch in &state.branches {
        let name = &branch.name;
        if !branch.is_head {
            let checkout = if branch.is_remote {
                Action::CheckoutRemoteBranch(name.clone())
            } else {
                Action::CheckoutBranch(name.clone())
            };
            list.push(Command::new("Branch", format!("Check out {name}"), vec![checkout]));
            list.push(Command::new("Branch", format!("Merge {name} into {current}"), vec![Action::MergeBranch(name.clone())]));
            list.push(Command::new("Branch", format!("Rebase {current} onto {name}"), vec![Action::RebaseOnto(name.clone())]));
            list.push(Command::new(
                "Review",
                format!("Compare {current} with {name}"),
                vec![Action::Compare { base: name.clone(), head: current.clone() }],
            ));
        }
        if let Some(target) = branch.target {
            list.push(Command::new(
                "Graph",
                format!("Show {name} in the graph"),
                vec![Action::SetView(View::History), Action::SelectCommit(target)],
            ));
        }
    }
    for tag in &state.tags {
        list.push(Command::new(
            "Graph",
            format!("Show tag {} in the graph", tag.name),
            vec![Action::SetView(View::History), Action::SelectCommit(tag.target)],
        ));
    }
    list
}

pub fn show(ctx: &egui::Context, palette: &mut Palette, commands: &[Command]) -> PaletteOutcome {
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        return PaletteOutcome::Closed;
    }
    let results = ranked(commands, &palette.query);
    palette.selected = palette.selected.min(results.len().saturating_sub(1));

    let mut run: Option<usize> = None;
    let modal = Modal::new(Id::unique("command-palette")).show(ctx, |ui| {
        ui.set_width(600.0);
        let input = ui.add(
            TextEdit::singleline(&mut palette.query)
                .hint_text("Type a command, branch or file…")
                .font(FontId::proportional(16.0))
                .desired_width(f32::INFINITY),
        );
        if std::mem::take(&mut palette.just_opened) || !input.has_focus() {
            input.request_focus();
        }
        if input.changed() {
            palette.selected = 0;
        }
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                palette.selected = (palette.selected + 1).min(results.len().saturating_sub(1));
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                palette.selected = palette.selected.saturating_sub(1);
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) && !results.is_empty() {
                run = Some(results[palette.selected]);
            }
        });
        ui.add_space(6.0);
        result_list(ui, commands, &results, palette, &mut run);
    });

    if let Some(index) = run {
        return PaletteOutcome::Run(commands[index].actions.clone());
    }
    if modal.should_close() { PaletteOutcome::Closed } else { PaletteOutcome::Open }
}

fn result_list(ui: &mut Ui, commands: &[Command], results: &[usize], palette: &mut Palette, run: &mut Option<usize>) {
    if results.is_empty() {
        ui.weak("No matching commands");
        return;
    }
    ScrollArea::vertical().max_height(420.0).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (position, &index) in results.iter().enumerate() {
            let command = &commands[index];
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
            let selected = position == palette.selected;
            if selected {
                ui.painter().rect_filled(rect, 4.0, ui.visuals().selection.bg_fill);
                response.scroll_to_me(None);
            } else if response.hovered() {
                ui.painter().rect_filled(rect, 4.0, ui.visuals().widgets.hovered.weak_bg_fill);
            }
            let weak = ui.visuals().weak_text_color();
            let text_color = if selected { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
            let painter = ui.painter_at(rect);
            painter.text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, command.group, FontId::proportional(11.0), weak);
            painter.text(rect.left_center() + vec2(92.0, 0.0), Align2::LEFT_CENTER, &command.title, FontId::proportional(14.0), text_color);
            if !command.hint.is_empty() {
                painter.text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, &command.hint, FontId::proportional(11.5), weak);
            }
            if response.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                palette.selected = position;
            }
            if response.clicked() {
                *run = Some(index);
            }
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let hint = RichText::new("↑↓ to choose · Enter to run · Esc to close").small().color(Color32::GRAY);
        ui.label(hint);
    });
}

/// Indices of commands matching `query`, best first.
fn ranked(commands: &[Command], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return (0..commands.len().min(MAX_RESULTS)).collect();
    }
    let mut scored: Vec<(i32, usize)> = commands
        .iter()
        .enumerate()
        .filter_map(|(i, c)| fuzzy_score(&c.title.to_lowercase(), &query).map(|score| (score, i)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().take(MAX_RESULTS).map(|(_, i)| i).collect()
}

/// Subsequence match; consecutive letters and word starts score higher.
fn fuzzy_score(text: &str, query: &str) -> Option<i32> {
    if let Some(pos) = text.find(query) {
        return Some(1000 - pos as i32);
    }
    let mut score = 0;
    let mut previous: Option<usize> = None;
    let mut chars = text.char_indices().peekable();
    for wanted in query.chars().filter(|c| !c.is_whitespace()) {
        let (pos, _) = chars.by_ref().find(|&(_, c)| c == wanted)?;
        let at_word_start = pos == 0 || text[..pos].ends_with([' ', '/', '-', '_', '.']);
        score += if previous.is_some_and(|p| p + 1 == pos) { 8 } else { 1 };
        if at_word_start {
            score += 6;
        }
        previous = Some(pos);
    }
    Some(score)
}
