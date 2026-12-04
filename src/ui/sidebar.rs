//! Left-hand panel: branches, remotes, tags and stashes.

use egui::{CollapsingHeader, RichText, ScrollArea, Ui};

use crate::actions::{Action, View};
use crate::git::{BranchInfo, StashInfo, TagInfo, short_oid};
use crate::state::RepoState;
use crate::ui::dialogs::Dialog;
use crate::ui::icons::{self, Icon};

pub fn show(ui: &mut Ui, state: &RepoState, actions: &mut Vec<Action>) {
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        local_branches(ui, state, actions);
        remotes(ui, state, actions);
        tags(ui, &state.tags, actions);
        stashes(ui, &state.stashes, actions);
    });
}

fn section(title: &str, count: usize) -> CollapsingHeader<'_> {
    CollapsingHeader::new(RichText::new(format!("{title}  ({count})")).strong())
        .id_salt(title)
        .default_open(true)
}

// ----------------------------------------------------------------------------
// Local branches

fn local_branches(ui: &mut Ui, state: &RepoState, actions: &mut Vec<Action>) {
    let branches: Vec<&BranchInfo> = state.local_branches().collect();
    section("Branches", branches.len()).show(ui, |ui| {
        if ui.small_button("+ New branch").clicked() {
            actions.push(Action::ShowDialog(Dialog::CreateBranch {
                name: String::new(),
                start: None,
                start_label: state.head.label(),
                checkout: true,
            }));
        }
        for branch in branches {
            local_branch_row(ui, branch, state, actions);
        }
    });
}

fn local_branch_row(ui: &mut Ui, branch: &BranchInfo, state: &RepoState, actions: &mut Vec<Action>) {
    let mut text = branch.name.clone();
    if branch.ahead > 0 {
        text.push_str(&format!("  ↑{}", branch.ahead));
    }
    if branch.behind > 0 {
        text.push_str(&format!("  ↓{}", branch.behind));
    }
    let label = if branch.is_head { RichText::new(text).strong() } else { RichText::new(text) };
    let response = ui
        .horizontal(|ui| {
            let dot_color = branch.is_head.then(|| ui.visuals().selection.stroke.color);
            icons::dot(ui, 3.2, dot_color);
            ui.selectable_label(branch.is_head, label)
        })
        .inner;
    let response = match &branch.upstream {
        Some(upstream) => response.on_hover_text(format!("Tracks {upstream}\nDouble-click to check out")),
        None => response.on_hover_text("No upstream\nDouble-click to check out"),
    };
    if response.double_clicked() && !branch.is_head {
        actions.push(Action::CheckoutBranch(branch.name.clone()));
    }

    let current = state.head.branch.clone().unwrap_or_else(|| "HEAD".to_owned());
    response.context_menu(|ui| {
        if !branch.is_head && ui.button("Check out").clicked() {
            actions.push(Action::CheckoutBranch(branch.name.clone()));
            ui.close();
        }
        if !branch.is_head {
            if ui.button(format!("Merge '{}' into '{current}'", branch.name)).clicked() {
                actions.push(Action::MergeBranch(branch.name.clone()));
                ui.close();
            }
            if ui.button(format!("Rebase '{current}' onto '{}'", branch.name)).clicked() {
                actions.push(Action::RebaseOnto(branch.name.clone()));
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Create branch from here…").clicked() {
            actions.push(Action::ShowDialog(Dialog::CreateBranch {
                name: String::new(),
                start: branch.target,
                start_label: branch.name.clone(),
                checkout: true,
            }));
            ui.close();
        }
        if ui.button("Rename…").clicked() {
            actions.push(Action::ShowDialog(Dialog::RenameBranch {
                old: branch.name.clone(),
                new: branch.name.clone(),
            }));
            ui.close();
        }
        if branch.upstream.is_some() && ui.button("Stop tracking upstream").clicked() {
            actions.push(Action::SetUpstream { branch: branch.name.clone(), upstream: None });
            ui.close();
        }
        if let Some(target) = branch.target
            && ui.button("Show in history").clicked()
        {
            actions.push(Action::SetView(View::History));
            actions.push(Action::SelectCommit(target));
            ui.close();
        }
        if ui.button("Copy name").clicked() {
            actions.push(Action::CopyText(branch.name.clone()));
            ui.close();
        }
        if !branch.is_head {
            ui.separator();
            if ui.button("Delete…").clicked() {
                actions.push(Action::ShowDialog(Dialog::confirm(
                    "Delete branch",
                    format!("Delete the local branch '{}'? Commits only on this branch may be lost.", branch.name),
                    "Delete",
                    Action::DeleteBranch(branch.name.clone()),
                )));
                ui.close();
            }
        }
    });
}

// ----------------------------------------------------------------------------
// Remotes

fn remotes(ui: &mut Ui, state: &RepoState, actions: &mut Vec<Action>) {
    section("Remotes", state.remotes.len()).show(ui, |ui| {
        if ui.small_button("+ Add remote").clicked() {
            actions.push(Action::ShowDialog(Dialog::AddRemote { name: String::new(), url: String::new() }));
        }
        for remote in &state.remotes {
            let prefix = format!("{}/", remote.name);
            let header = CollapsingHeader::new(&remote.name).id_salt(("remote", &remote.name)).show(ui, |ui| {
                for branch in state.remote_branches().filter(|b| b.name.starts_with(&prefix)) {
                    remote_branch_row(ui, branch, &prefix, actions);
                }
            });
            header.header_response.on_hover_text(&remote.url).context_menu(|ui| {
                if ui.button("Copy URL").clicked() {
                    actions.push(Action::CopyText(remote.url.clone()));
                    ui.close();
                }
                if ui.button("Remove remote…").clicked() {
                    actions.push(Action::ShowDialog(Dialog::confirm(
                        "Remove remote",
                        format!("Remove the remote '{}'? Its remote-tracking branches are removed too.", remote.name),
                        "Remove",
                        Action::RemoveRemote(remote.name.clone()),
                    )));
                    ui.close();
                }
            });
        }
    });
}

fn remote_branch_row(ui: &mut Ui, branch: &BranchInfo, prefix: &str, actions: &mut Vec<Action>) {
    let short = branch.name.strip_prefix(prefix).unwrap_or(&branch.name);
    let response = ui.selectable_label(false, short).on_hover_text("Double-click to check out");
    if response.double_clicked() {
        actions.push(Action::CheckoutRemoteBranch(branch.name.clone()));
    }
    response.context_menu(|ui| {
        if ui.button("Check out as local branch").clicked() {
            actions.push(Action::CheckoutRemoteBranch(branch.name.clone()));
            ui.close();
        }
        if ui.button("Merge into current branch").clicked() {
            actions.push(Action::MergeBranch(branch.name.clone()));
            ui.close();
        }
        if ui.button("Rebase current branch onto this").clicked() {
            actions.push(Action::RebaseOnto(branch.name.clone()));
            ui.close();
        }
        if let Some(target) = branch.target
            && ui.button("Show in history").clicked()
        {
            actions.push(Action::SetView(View::History));
            actions.push(Action::SelectCommit(target));
            ui.close();
        }
        if ui.button("Copy name").clicked() {
            actions.push(Action::CopyText(branch.name.clone()));
            ui.close();
        }
        ui.separator();
        if ui.button("Delete on remote…").clicked() {
            actions.push(Action::ShowDialog(Dialog::confirm(
                "Delete remote branch",
                format!("Delete '{}' from the remote server? This affects everyone using it.", branch.name),
                "Delete",
                Action::DeleteRemoteBranch(branch.name.clone()),
            )));
            ui.close();
        }
    });
}

// ----------------------------------------------------------------------------
// Tags and stashes

fn tags(ui: &mut Ui, tags: &[TagInfo], actions: &mut Vec<Action>) {
    section("Tags", tags.len()).default_open(false).show(ui, |ui| {
        for tag in tags {
            let response = ui
                .horizontal(|ui| {
                    icons::inline(ui, Icon::Tag, 13.0, ui.visuals().weak_text_color());
                    ui.selectable_label(false, &tag.name)
                })
                .inner;
            let response = match &tag.message {
                Some(message) => response.on_hover_text(message),
                None => response,
            };
            if response.clicked() {
                actions.push(Action::SetView(View::History));
                actions.push(Action::SelectCommit(tag.target));
            }
            response.context_menu(|ui| {
                if ui.button("Check out (detached)").clicked() {
                    actions.push(Action::CheckoutCommit(tag.target));
                    ui.close();
                }
                if ui.button("Push tag to origin").clicked() {
                    actions.push(Action::PushTag(tag.name.clone()));
                    ui.close();
                }
                if ui.button("Copy name").clicked() {
                    actions.push(Action::CopyText(tag.name.clone()));
                    ui.close();
                }
                ui.separator();
                if ui.button("Delete…").clicked() {
                    actions.push(Action::ShowDialog(Dialog::confirm(
                        "Delete tag",
                        format!("Delete the local tag '{}'?", tag.name),
                        "Delete",
                        Action::DeleteTag(tag.name.clone()),
                    )));
                    ui.close();
                }
            });
        }
    });
}

fn stashes(ui: &mut Ui, stashes: &[StashInfo], actions: &mut Vec<Action>) {
    section("Stashes", stashes.len()).show(ui, |ui| {
        if ui.small_button("+ Stash changes").clicked() {
            actions.push(Action::ShowDialog(Dialog::Stash { message: String::new(), include_untracked: true }));
        }
        for stash in stashes {
            let response = ui
                .selectable_label(false, format!("stash@{{{}}} {}", stash.index, stash.message))
                .on_hover_text(format!("{} — click to view", short_oid(stash.id)));
            if response.clicked() {
                actions.push(Action::ShowStash(stash.id));
            }
            response.context_menu(|ui| {
                if ui.button("Apply").clicked() {
                    actions.push(Action::StashApply(stash.index));
                    ui.close();
                }
                if ui.button("Pop (apply and drop)").clicked() {
                    actions.push(Action::StashPop(stash.index));
                    ui.close();
                }
                ui.separator();
                if ui.button("Drop…").clicked() {
                    actions.push(Action::ShowDialog(Dialog::confirm(
                        "Drop stash",
                        format!("Permanently delete stash@{{{}}}?", stash.index),
                        "Drop",
                        Action::StashDrop(stash.index),
                    )));
                    ui.close();
                }
            });
        }
    });
}
