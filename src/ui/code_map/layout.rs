//! Places the map in world coordinates: one box per folder holding its files,
//! arranged in columns (shortest column first) in path order so related
//! folders stay close. Collapsed folders shrink to their header, and edges
//! to their files attach to the folder box instead.

use std::collections::{BTreeMap, HashSet};

use egui::{Pos2, Rect, pos2, vec2};

use crate::codemap::CodeMap;
use crate::state::CodeMapState;

pub const GROUP_WIDTH: f32 = 230.0;
pub const NODE_WIDTH: f32 = GROUP_WIDTH - 2.0 * PADDING;
pub const NODE_HEIGHT: f32 = 24.0;
pub const HEADER_HEIGHT: f32 = 28.0;
const NODE_GAP: f32 = 6.0;
const PADDING: f32 = 10.0;
const COLLAPSED_BODY: f32 = 22.0;
const GROUP_GAP: f32 = 46.0;
/// Width-to-height ratio the arrangement aims for.
const ASPECT: f32 = 16.0 / 9.0;

/// Something an edge can attach to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Endpoint {
    File(usize),
    Group(usize),
}

pub struct GroupBox {
    pub dir: String,
    pub rect: Rect,
    pub collapsed: bool,
    /// Visible files in this folder (indices into the map's files).
    pub files: Vec<usize>,
}

impl GroupBox {
    pub fn header(&self) -> Rect {
        Rect::from_min_size(self.rect.min, vec2(self.rect.width(), HEADER_HEIGHT))
    }
}

pub struct MapEdge {
    pub from: Endpoint,
    pub to: Endpoint,
    /// Files at either end, to highlight the edges of the selected file.
    pub files: Vec<(usize, usize)>,
}

pub struct MapLayout {
    pub groups: Vec<GroupBox>,
    /// World rect of each file node; `None` when hidden or folded away.
    pub nodes: Vec<Option<Rect>>,
    /// Group of each file; `None` when hidden by a filter.
    pub group_of: Vec<Option<usize>>,
    pub edges: Vec<MapEdge>,
    pub bounds: Rect,
}

impl MapLayout {
    pub fn compute(map: &CodeMap, state: &CodeMapState) -> Self {
        let view = &state.view;
        let mut by_dir: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (index, file) in map.files.iter().enumerate() {
            if !view.hidden.contains(&file.category) {
                by_dir.entry(file.dir.as_str()).or_default().push(index);
            }
        }

        let mut groups: Vec<GroupBox> = by_dir
            .into_iter()
            .map(|(dir, files)| {
                let collapsed = view.collapsed.contains(dir);
                let height = group_height(files.len(), collapsed);
                GroupBox { dir: dir.to_owned(), rect: Rect::from_min_size(Pos2::ZERO, vec2(GROUP_WIDTH, height)), collapsed, files }
            })
            .collect();
        arrange(&mut groups);

        let mut nodes = vec![None; map.files.len()];
        let mut group_of = vec![None; map.files.len()];
        for (g, group) in groups.iter().enumerate() {
            for (row, &file) in group.files.iter().enumerate() {
                group_of[file] = Some(g);
                if !group.collapsed {
                    let top = group.rect.top() + HEADER_HEIGHT + PADDING + row as f32 * (NODE_HEIGHT + NODE_GAP);
                    nodes[file] = Some(Rect::from_min_size(pos2(group.rect.left() + PADDING, top), vec2(NODE_WIDTH, NODE_HEIGHT)));
                }
            }
        }

        let edges = aggregate_edges(map, &nodes, &group_of);
        let bounds = groups.iter().map(|g| g.rect).reduce(|a, b| a.union(b)).unwrap_or(Rect::ZERO);
        Self { groups, nodes, group_of, edges, bounds }
    }

    /// World rect an endpoint is drawn at.
    pub fn endpoint_rect(&self, endpoint: Endpoint) -> Rect {
        match endpoint {
            Endpoint::File(file) => self.nodes[file].unwrap_or(Rect::NOTHING),
            Endpoint::Group(group) => self.groups[group].rect,
        }
    }

    /// Where a file is: its node, or its folder when the folder is collapsed.
    pub fn file_anchor(&self, file: usize) -> Option<Rect> {
        self.nodes[file].or_else(|| self.group_of[file].map(|g| self.groups[g].rect))
    }
}

fn group_height(files: usize, collapsed: bool) -> f32 {
    if collapsed || files == 0 {
        HEADER_HEIGHT + COLLAPSED_BODY
    } else {
        HEADER_HEIGHT + 2.0 * PADDING + files as f32 * (NODE_HEIGHT + NODE_GAP) - NODE_GAP
    }
}

/// Masonry: each group goes into the currently shortest column.
fn arrange(groups: &mut [GroupBox]) {
    let area: f32 = groups.iter().map(|g| (g.rect.height() + GROUP_GAP) * (GROUP_WIDTH + GROUP_GAP)).sum();
    let target_width = (area * ASPECT).sqrt();
    let columns = ((target_width / (GROUP_WIDTH + GROUP_GAP)).round() as usize).clamp(1, groups.len().max(1));
    let mut heights = vec![0.0_f32; columns];
    for group in groups.iter_mut() {
        let (column, top) = heights
            .iter()
            .copied()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0, 0.0));
        let min = pos2(column as f32 * (GROUP_WIDTH + GROUP_GAP), top);
        group.rect = Rect::from_min_size(min, group.rect.size());
        heights[column] = top + group.rect.height() + GROUP_GAP;
    }
}

/// One edge per pair of visible endpoints; edges inside a collapsed folder disappear.
fn aggregate_edges(map: &CodeMap, nodes: &[Option<Rect>], group_of: &[Option<usize>]) -> Vec<MapEdge> {
    let endpoint = |file: usize| -> Option<Endpoint> {
        let group = group_of[file]?;
        Some(if nodes[file].is_some() { Endpoint::File(file) } else { Endpoint::Group(group) })
    };
    let mut merged: BTreeMap<(Endpoint, Endpoint), Vec<(usize, usize)>> = BTreeMap::new();
    let mut seen = HashSet::new();
    for &(from, to) in &map.edges {
        let (Some(a), Some(b)) = (endpoint(from), endpoint(to)) else { continue };
        if a != b && seen.insert((from, to)) {
            merged.entry((a, b)).or_default().push((from, to));
        }
    }
    merged.into_iter().map(|((from, to), files)| MapEdge { from, to, files }).collect()
}
