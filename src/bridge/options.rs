//! Optional styling and defaults for edges, the connection line, and fits.

use nsh_core::prelude::*;

use super::js::Point;
use crate::core::edges::{MarkerSpec, PathOptions};

use super::enums::{ConnectionLineKind, EdgeKind, MarkerType};

/// A marker drawn at one end of an edge.
///
/// `width` and `height` are the marker viewport size in stroke-width
/// units (20 when absent): the drawn arrow is a quarter as long as the
/// viewport is wide. A zero or negative size draws nothing. The color
/// overrides the canvas default when set.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct EdgeMarker {
    /// The arrow shape. Required.
    pub kind: MarkerType,

    /// The marker's ink; the canvas default when absent.
    pub color: Option<String>,

    /// The marker viewport width in stroke-width units (default: 20).
    pub width: Option<f64>,

    /// The marker viewport height in stroke-width units (default: 20).
    pub height: Option<f64>,

    /// The marker outline stroke width in marker units (default: 1). A
    /// non-finite or non-positive value falls back to 1.
    pub stroke_width: Option<f64>,
}

impl From<EdgeMarker> for MarkerSpec {
    fn from(marker: EdgeMarker) -> Self {
        Self {
            kind: marker.kind.into(),
            color: marker.color,
            width: marker.width,
            height: marker.height,
            stroke_width: marker.stroke_width,
        }
    }
}

impl From<MarkerSpec> for EdgeMarker {
    fn from(marker: MarkerSpec) -> Self {
        Self {
            kind: marker.kind.into(),
            color: marker.color,
            width: marker.width,
            height: marker.height,
            stroke_width: marker.stroke_width,
        }
    }
}

/// Route options for an edge. Each field applies only to the kinds that use
/// it, and absent fields take the reference defaults.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct EdgePathOptions {
    /// Bézier curvature (default: 0.25); bezier only.
    pub curvature: Option<f64>,

    /// Smoothstep corner radius (default: 5); smoothstep only.
    pub border_radius: Option<f64>,

    /// How far a step or smoothstep route leaves a handle (default: 20).
    pub offset: Option<f64>,

    /// Where a smoothstep bends (default: 0.5); smoothstep only.
    pub step_position: Option<f64>,

    /// Overrides the derived bend center; both coordinates or neither.
    pub center: Option<Point>,
}

impl From<&EdgePathOptions> for PathOptions {
    fn from(options: &EdgePathOptions) -> Self {
        Self {
            curvature: options.curvature,
            border_radius: options.border_radius,
            offset: options.offset,
            step_position: options.step_position,
            center: options.center.map(Into::into),
        }
    }
}

impl From<EdgePathOptions> for PathOptions {
    fn from(options: EdgePathOptions) -> Self {
        Self::from(&options)
    }
}

impl From<PathOptions> for EdgePathOptions {
    fn from(options: PathOptions) -> Self {
        Self {
            curvature: options.curvature,
            border_radius: options.border_radius,
            offset: options.offset,
            step_position: options.step_position,
            center: options.center.map(Into::into),
        }
    }
}

/// Defaults for edges that do not set a field themselves.
///
/// `kind`, `path_options` and the markers resolve the same way as `animated`,
/// `selectable` and `deletable`: a per-edge value wins, otherwise the default
/// applies.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct DefaultEdgeOptions {
    /// The route an edge without a kind uses.
    pub kind: Option<EdgeKind>,

    /// The route options an edge without its own uses.
    pub path_options: Option<EdgePathOptions>,

    /// The source marker an edge without its own uses.
    pub marker_start: Option<EdgeMarker>,

    /// The target marker an edge without its own uses.
    pub marker_end: Option<EdgeMarker>,

    /// Whether edges without their own value animate. This ORs with a
    /// per-edge `animated: true`; a per-edge `false` does not suppress it.
    pub animated: Option<bool>,

    /// Whether edges without their own value are selectable.
    pub selectable: Option<bool>,

    /// Whether edges without their own value are deletable.
    pub deletable: Option<bool>,
}

/// The ink and width of the in-progress connection line.
///
/// Absent fields keep the canvas look: the `muted-foreground` ink, a
/// 1-point stroke, and a solid line.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct ConnectionLineStyle {
    /// The line's ink; `muted-foreground` when absent or unreadable.
    pub color: Option<String>,

    /// The line's width in flow points; 1 point otherwise.
    pub width: Option<f64>,

    /// Whether the line paints as dashes (default: false).
    #[prop(default)]
    pub dashed: bool,
}

/// What a custom in-progress line renderer receives, in flow points.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ConnectionLineRender {
    /// The fixed handle anchor the line starts at.
    pub from: Point,

    /// The live pointer in flow points, snapped to the target handle's
    /// anchor when a drop there would connect.
    pub to: Point,

    /// The line kind the view is configured with.
    pub kind: ConnectionLineKind,

    /// Whether a drop at `to` would connect.
    ///
    /// False while `live_tracking` is off, when no live target is resolved.
    pub valid: bool,
}

/// Options for the initial and controller fits.
///
/// `duration`, `ease`, `interpolate` and `nodes` stay unported: the canvas
/// animates through its own viewport animation, and a fit frames the graph.
#[derive(Debug, Clone, PartialEq, Default, JsObject)]
pub struct FitViewOptions {
    /// Padding around the graph, as a fraction of each view dimension
    /// removed from every side; 5% when unset or outside `[0, 0.5)`.
    pub padding: Option<f64>,

    /// Whether hidden nodes count toward the framed box (default: false).
    pub include_hidden_nodes: Option<bool>,

    /// The smallest zoom the fit may choose; the view's limit when unset. An
    /// option may widen the range, matching the reference.
    pub min_zoom: Option<f64>,

    /// The largest zoom the fit may choose; the view's limit when unset.
    pub max_zoom: Option<f64>,

    /// Whether the view animates to the fitted viewport. The mount fit
    /// follows it (`false` when unset), with or without a controller; the
    /// controls' fit defaults to `true`, and an explicit
    /// `Controller.fit_view` follows `animateViewport` instead.
    pub animate: Option<bool>,
}
