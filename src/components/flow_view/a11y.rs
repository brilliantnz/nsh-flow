//! Accessible strings for the flow canvas.
//!
//! The `AriaStrings` implementation resolves the app's label config over the
//! English defaults and renders the per-item names and announcements.

use crate::bridge::AriaLabelConfig;

/// The strings assistive technologies read, with their English defaults
/// resolved.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AriaStrings {
    /// The canvas landmark's name.
    pub(crate) flow: String,

    /// One node's name template.
    pub(crate) node: String,

    /// One edge's name template.
    pub(crate) edge: String,

    /// The selection announcement template.
    pub(crate) selection: String,

    /// The move announcement template.
    pub(crate) move_node: String,

    /// The deletion announcement template.
    pub(crate) deletion: String,

    /// The announcement when nothing is selected.
    pub(crate) nothing: String,

    /// The zoom-in button's name.
    pub(crate) zoom_in: String,

    /// The zoom-out button's name.
    pub(crate) zoom_out: String,

    /// The fit-view button's name.
    pub(crate) fit_view: String,

    /// The lock button's name while interactive.
    pub(crate) lock: String,

    /// The lock button's name while locked.
    pub(crate) unlock: String,

    /// The controls group's name.
    pub(crate) controls: String,

    /// The minimap's name.
    pub(crate) minimap: String,

    /// The edge-label layer's name.
    pub(crate) edge_labels: String,

    /// The viewport portal's name.
    pub(crate) viewport_overlay: String,

    /// The node toolbar's name.
    pub(crate) node_toolbar: String,

    /// The edge toolbar's name.
    pub(crate) edge_toolbar: String,
}

impl AriaStrings {
    /// Resolves `config` over the English defaults.
    pub(crate) fn resolve(config: Option<&AriaLabelConfig>) -> Self {
        Self {
            flow: config
                .and_then(|config| config.flow.clone())
                .unwrap_or_else(|| "Flow canvas".to_owned()),
            node: config
                .and_then(|config| config.node.clone())
                .unwrap_or_else(|| "node {id}".to_owned()),
            edge: config
                .and_then(|config| config.edge.clone())
                .unwrap_or_else(|| "edge {id}".to_owned()),
            selection: config
                .and_then(|config| config.selection.clone())
                .unwrap_or_else(|| "{nodes} and {edges} selected".to_owned()),
            move_node: config
                .and_then(|config| config.move_.clone())
                .unwrap_or_else(|| {
                    "Moved selected node {direction}. New position, x: {x}, y: {y}".to_owned()
                }),
            deletion: config
                .and_then(|config| config.deletion.clone())
                .unwrap_or_else(|| "{nodes} and {edges} deleted".to_owned()),
            nothing: config
                .and_then(|config| config.nothing.clone())
                .unwrap_or_else(|| "Nothing selected".to_owned()),
            zoom_in: config
                .and_then(|config| config.zoom_in.clone())
                .unwrap_or_else(|| "Zoom in".to_owned()),
            zoom_out: config
                .and_then(|config| config.zoom_out.clone())
                .unwrap_or_else(|| "Zoom out".to_owned()),
            fit_view: config
                .and_then(|config| config.fit_view.clone())
                .unwrap_or_else(|| "Fit view".to_owned()),
            lock: config
                .and_then(|config| config.lock.clone())
                .unwrap_or_else(|| "Lock canvas".to_owned()),
            unlock: config
                .and_then(|config| config.unlock.clone())
                .unwrap_or_else(|| "Unlock canvas".to_owned()),
            controls: config
                .and_then(|config| config.controls.clone())
                .unwrap_or_else(|| "Canvas controls".to_owned()),
            minimap: config
                .and_then(|config| config.minimap.clone())
                .unwrap_or_else(|| "Minimap".to_owned()),
            edge_labels: config
                .and_then(|config| config.edge_labels.clone())
                .unwrap_or_else(|| "Edge labels".to_owned()),
            viewport_overlay: config
                .and_then(|config| config.viewport_overlay.clone())
                .unwrap_or_else(|| "Viewport overlay".to_owned()),
            node_toolbar: config
                .and_then(|config| config.node_toolbar.clone())
                .unwrap_or_else(|| "Node toolbar".to_owned()),
            edge_toolbar: config
                .and_then(|config| config.edge_toolbar.clone())
                .unwrap_or_else(|| "Edge toolbar".to_owned()),
        }
    }

    /// One node's accessible name.
    pub(crate) fn node_label(&self, id: &str) -> String {
        self.node.replace("{id}", id)
    }

    /// One edge's accessible name.
    pub(crate) fn edge_label(&self, id: &str) -> String {
        self.edge.replace("{id}", id)
    }

    /// The selection announcement for `nodes` selected nodes and `edges`
    /// selected edges.
    pub(crate) fn selection_text(&self, nodes: usize, edges: usize) -> String {
        if nodes == 0 && edges == 0 {
            return self.nothing.clone();
        }

        self.selection
            .replace("{nodes}", &count_phrase(nodes, "node"))
            .replace("{edges}", &count_phrase(edges, "edge"))
    }

    /// The move announcement for a selection moved `direction`, landing at
    /// (`x`, `y`).
    pub(crate) fn move_text(&self, direction: &str, x: f64, y: f64) -> String {
        self.move_node
            .replace("{direction}", direction)
            .replace("{x}", &format!("{}", x.round()))
            .replace("{y}", &format!("{}", y.round()))
    }

    /// The deletion announcement for `nodes` deleted nodes and `edges`
    /// deleted edges.
    pub(crate) fn deletion_text(&self, nodes: usize, edges: usize) -> String {
        self.deletion
            .replace("{nodes}", &count_phrase(nodes, "node"))
            .replace("{edges}", &count_phrase(edges, "edge"))
    }
}

/// `count` plus its noun, with English plurals: `no edges`, `1 node`,
/// `2 nodes`.
fn count_phrase(count: usize, noun: &str) -> String {
    match count {
        0 => format!("no {noun}s"),
        1 => format!("1 {noun}"),
        count => format!("{count} {noun}s"),
    }
}
