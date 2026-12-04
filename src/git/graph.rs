//! Lane layout for the commit graph shown next to the history.
//!
//! Commits arrive newest-first. Each lane remembers the commit it expects to
//! see next. A commit takes the lane that was waiting for it (or a free one),
//! then hands that lane to its first parent and opens lanes for other parents.
//! Lanes never move sideways, so pass-through edges are always vertical.

use git2::Oid;

use super::models::CommitInfo;

/// A line segment between two lane columns, within half a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    /// Lane whose colour the edge uses.
    pub color_lane: usize,
}

#[derive(Debug, Clone, Default)]
pub struct GraphRow {
    /// Column of this commit's dot.
    pub column: usize,
    /// Edges from the top of the row to its middle.
    pub upper: Vec<Edge>,
    /// Edges from the middle of the row to its bottom.
    pub lower: Vec<Edge>,
    /// Number of columns this row needs.
    pub width: usize,
}

pub fn layout(commits: &[CommitInfo]) -> Vec<GraphRow> {
    let mut lanes: Vec<Option<Oid>> = Vec::new();
    let mut rows = Vec::with_capacity(commits.len());

    for commit in commits {
        let before = lanes.clone();
        let column = before
            .iter()
            .position(|lane| *lane == Some(commit.id))
            .unwrap_or_else(|| claim_free_lane(&mut lanes));

        let upper = before
            .iter()
            .enumerate()
            .filter_map(|(i, lane)| match lane {
                Some(id) if *id == commit.id => Some(Edge { from: i, to: column, color_lane: i }),
                Some(_) => Some(Edge { from: i, to: i, color_lane: i }),
                None => None,
            })
            .collect();

        // Every lane that was waiting for this commit ends here.
        for lane in lanes.iter_mut() {
            if *lane == Some(commit.id) {
                *lane = None;
            }
        }

        let mut parent_columns = Vec::with_capacity(commit.parents.len());
        for (n, parent) in commit.parents.iter().enumerate() {
            let existing = lanes.iter().position(|lane| *lane == Some(*parent));
            let parent_column = match existing {
                Some(col) => col,
                None if n == 0 => column,
                None => claim_free_lane(&mut lanes),
            };
            lanes[parent_column] = Some(*parent);
            parent_columns.push(parent_column);
        }

        let mut lower: Vec<Edge> = lanes
            .iter()
            .enumerate()
            .filter(|(i, lane)| lane.is_some() && !parent_columns.contains(i))
            .map(|(i, _)| Edge { from: i, to: i, color_lane: i })
            .collect();
        for &parent_column in &parent_columns {
            // Lanes that already existed keep their own vertical line too.
            if before.get(parent_column).is_some_and(Option::is_some) && parent_column != column {
                lower.push(Edge { from: parent_column, to: parent_column, color_lane: parent_column });
            }
            let color_lane = parent_column.max(column);
            lower.push(Edge { from: column, to: parent_column, color_lane });
        }

        while lanes.last() == Some(&None) {
            lanes.pop();
        }

        let width = before.len().max(lanes.len()).max(column + 1);
        rows.push(GraphRow { column, upper, lower, width });
    }
    rows
}

fn claim_free_lane(lanes: &mut Vec<Option<Oid>>) -> usize {
    match lanes.iter().position(Option::is_none) {
        Some(i) => i,
        None => {
            lanes.push(None);
            lanes.len() - 1
        }
    }
}
