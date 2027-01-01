//! Connection shapes: rules, pending connections, reports, and reconnect options.

use nsh_core::prelude::*;

use crate::core::hit::ConnectionRule as CoreConnectionRule;

use super::enums::ConnectionMode;

/// A declarative connection rule: what the view and a handle may accept.
///
/// Absent fields leave the default: strict pairing, no connection cap, no
/// cycle, and no node-kind restriction.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct ConnectionRule {
    /// How handles may pair (default: strict).
    pub mode: Option<ConnectionMode>,

    /// The most connections one from-side handle may have before another is
    /// rejected.
    pub max_connections: Option<u32>,

    /// Whether a connection that closes a cycle is allowed (default: false).
    pub allow_cycles: Option<bool>,

    /// Node kinds a connection's source may have, when restricted.
    #[prop(ts = "string[] | null")]
    pub source_kinds: Option<Vec<String>>,

    /// Node kinds a connection's target may have, when restricted.
    #[prop(ts = "string[] | null")]
    pub target_kinds: Option<Vec<String>>,
}

impl ConnectionRule {
    /// Builds the core rule.
    pub(crate) fn to_core(&self) -> CoreConnectionRule {
        CoreConnectionRule {
            mode: self.mode.unwrap_or_default().into(),
            max_connections: self
                .max_connections
                .map(|max| usize::try_from(max).unwrap_or(usize::MAX)),
            allow_cycles: self.allow_cycles.unwrap_or(false),
            source_kinds: self.source_kinds.clone(),
            target_kinds: self.target_kinds.clone(),
        }
    }
}

/// A connection to turn into an edge (no id needed).
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Connection {
    /// Identifier of the node the edge leaves.
    pub source: String,

    /// Source handle identifier, when one is given.
    pub source_handle: Option<String>,

    /// Identifier of the node the edge reaches.
    pub target: String,

    /// Target handle identifier, when one is given.
    pub target_handle: Option<String>,
}

/// A connection the controller reports, tied to the edge that carries it.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct NodeConnection {
    /// Identifier of the node the edge leaves.
    pub source: String,

    /// Source handle identifier, or `null` when none is given.
    #[prop(nullable)]
    pub source_handle: Option<String>,

    /// Identifier of the node the edge reaches.
    pub target: String,

    /// Target handle identifier, or `null` when none is given.
    #[prop(nullable)]
    pub target_handle: Option<String>,

    /// Identifier of the edge carrying the connection.
    pub edge_id: String,
}

/// How a reconnect treats the edge id.
///
/// The reference regenerates the id from the new connection by default; set
/// `should_replace_id` to false to keep the old one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsObject)]
#[non_exhaustive]
pub struct ReconnectOptions {
    /// Whether to regenerate the id from the connection (default: true).
    #[prop(default = true)]
    pub should_replace_id: bool,
}

impl Default for ReconnectOptions {
    fn default() -> Self {
        Self {
            should_replace_id: true,
        }
    }
}
