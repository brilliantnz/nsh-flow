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
            flow: pick(
                config.and_then(|config| config.flow.as_ref()),
                "Flow canvas",
            ),
            node: pick(config.and_then(|config| config.node.as_ref()), "node {id}"),
            edge: pick(config.and_then(|config| config.edge.as_ref()), "edge {id}"),
            selection: pick(
                config.and_then(|config| config.selection.as_ref()),
                "{nodes} and {edges} selected",
            ),
            move_node: pick(
                config.and_then(|config| config.move_.as_ref()),
                "Moved selected node {direction}. New position, x: {x}, y: {y}",
            ),
            deletion: pick(
                config.and_then(|config| config.deletion.as_ref()),
                "{nodes} and {edges} deleted",
            ),
            nothing: pick(
                config.and_then(|config| config.nothing.as_ref()),
                "Nothing selected",
            ),
            zoom_in: pick(config.and_then(|config| config.zoom_in.as_ref()), "Zoom in"),
            zoom_out: pick(
                config.and_then(|config| config.zoom_out.as_ref()),
                "Zoom out",
            ),
            fit_view: pick(
                config.and_then(|config| config.fit_view.as_ref()),
                "Fit view",
            ),
            lock: pick(
                config.and_then(|config| config.lock.as_ref()),
                "Lock canvas",
            ),
            unlock: pick(
                config.and_then(|config| config.unlock.as_ref()),
                "Unlock canvas",
            ),
            controls: pick(
                config.and_then(|config| config.controls.as_ref()),
                "Canvas controls",
            ),
            minimap: pick(config.and_then(|config| config.minimap.as_ref()), "Minimap"),
            edge_labels: pick(
                config.and_then(|config| config.edge_labels.as_ref()),
                "Edge labels",
            ),
            viewport_overlay: pick(
                config.and_then(|config| config.viewport_overlay.as_ref()),
                "Viewport overlay",
            ),
            node_toolbar: pick(
                config.and_then(|config| config.node_toolbar.as_ref()),
                "Node toolbar",
            ),
            edge_toolbar: pick(
                config.and_then(|config| config.edge_toolbar.as_ref()),
                "Edge toolbar",
            ),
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

/// The configured label, or its English default.
fn pick(value: Option<&String>, default: &str) -> String {
    value.cloned().unwrap_or_else(|| default.to_owned())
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
