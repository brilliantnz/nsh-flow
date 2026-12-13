//! Props accepted by the flow canvas.
//!
//! [`NshFlowViewProps`] is the whole prop surface of the canvas: every field
//! documents its default and read timing, so the component entry point keeps
//! only the events, the shared scope, and the render glue.

use nsh_core::prelude::*;

use crate::bridge::{
    AriaLabelConfig, BeforeDelete, ConnectionLineKind, ConnectionLineRender, ConnectionLineStyle,
    ConnectionRule, DefaultEdgeOptions, EdgeRender, ErrorHandler, Extent, FitViewOptions, KeySpec,
    NodeRender, PanOnScrollMode, PanelPosition, SelectionMode, ZIndexMode,
};
use crate::controller::ControllerHandle;
use crate::core::viewport::{Point, Viewport};

use super::input::DEFAULT_SELECTION_KEY;
use super::{DEFAULT_ANIMATED_DASH_FRAME_RATE, DEFAULT_DELETE_KEY};

/// The props of [`NshFlowView`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct NshFlowViewProps {
    /// The controller that owns the graph. When present it is the source of
    /// truth: the view mirrors its nodes, edges and viewport, reports its
    /// layout size, and writes gestures and fits back through it.
    pub controller: Prop<Option<ControllerHandle>>,

    /// The nodes to draw when no controller is given; empty when left out.
    #[prop(default)]
    pub nodes: Prop<Vec<NodeRender>>,

    /// The edges to draw when no controller is given; empty when left out.
    #[prop(default)]
    pub edges: Prop<Vec<EdgeRender>>,

    /// The viewport to show when no controller is given. Changing it moves
    /// both layers; gestures report their result through `onViewportChange`.
    pub viewport: Prop<Option<Viewport>>,

    /// Nodes an uncontrolled canvas starts with. Ignored when `nodes` is
    /// non-empty or a controller is given; the canvas then owns the list.
    #[prop(default)]
    pub default_nodes: Prop<Vec<NodeRender>>,

    /// Edges an uncontrolled canvas starts with. Ignored when `edges` is
    /// non-empty or a controller is given.
    #[prop(default)]
    pub default_edges: Prop<Vec<EdgeRender>>,

    /// The viewport an uncontrolled canvas starts with, when `viewport` names
    /// none. Read once at mount.
    pub default_viewport: Prop<Option<Viewport>>,

    /// Smallest zoom a gesture may reach. Read once at mount; an invalid
    /// range (min above max, non-finite) falls back to the default 0.5–2.
    pub min_zoom: Prop<Option<f64>>,

    /// Largest zoom a gesture may reach. Read once at mount; an invalid
    /// range falls back to the default 0.5–2.
    pub max_zoom: Prop<Option<f64>>,

    /// Fits the nodes into the view once, on the first layout with content.
    #[prop(default)]
    pub fit_view: Prop<bool>,

    /// Padding, zoom bounds and hidden-node handling for that fit.
    pub fit_view_options: Prop<Option<FitViewOptions>>,

    /// Whether the wheel pans the view instead of zooming it (default: false).
    ///
    /// A Control-wheel still zooms: macOS reports a trackpad pinch as
    /// Control-wheel on some platforms, and it stays a pinch here.
    #[prop(default)]
    pub pan_on_scroll: Prop<bool>,

    /// Which axes the wheel pans on when `pan_on_scroll` is on (default:
    /// both).
    #[prop(default)]
    pub pan_on_scroll_mode: Prop<PanOnScrollMode>,

    /// How far a wheel pans per unit of its delta, when `pan_on_scroll` is on
    /// (default: 1).
    #[prop(default = 1.0)]
    pub pan_on_scroll_speed: Prop<f64>,

    /// Whether the wheel zooms the view (default: true).
    #[prop(default = true)]
    pub zoom_on_scroll: Prop<bool>,

    /// Whether a touchpad pinch zooms the view (default: true).
    #[prop(default = true)]
    pub zoom_on_pinch: Prop<bool>,

    /// Whether a double press zooms the view around the pointer (default:
    /// true).
    #[prop(default = true)]
    pub zoom_on_double_click: Prop<bool>,

    /// Whether the canvas accepts pointer and gesture input (default: true).
    ///
    /// Locking (false) turns off pan, wheel and pinch zoom, box selection,
    /// selection presses and node drags. The delete key, keyboard focus, and
    /// the app's own controller writes stay active.
    #[prop(default = true)]
    pub interactive: Prop<bool>,

    /// Whether a background drag pans the view (default: true).
    ///
    /// One switch for both buttons: a primary drag pans, and a secondary
    /// press pans once it moves past `pane_drag_threshold`, otherwise it
    /// reports [`NshFlowViewEvent::PaneContextMenu`]. With this off, a
    /// secondary press reports the menu immediately instead of panning.
    #[prop(default = true)]
    pub pan_on_drag: Prop<bool>,

    /// How far a press moves before a node drag starts, in points (default:
    /// 1). Read once at mount; a non-finite or negative value falls back to 1.
    #[prop(default = 1.0)]
    pub node_drag_threshold: Prop<f64>,

    /// How far a press moves before a pane pan or selection box starts, in
    /// points (default: 1). Read once at mount; a non-finite or negative
    /// value falls back to 1.
    #[prop(default = 1.0)]
    pub pane_drag_threshold: Prop<f64>,

    /// How far a press moves before a connection drag starts, in points
    /// (default: 1). Read once at mount; a non-finite or negative value
    /// falls back to 1.
    #[prop(default = 1.0)]
    pub connection_drag_threshold: Prop<f64>,

    /// The flow-space extent the visible view stays inside, as a rectangle or
    /// two corners; absent means no limit.
    ///
    /// The controller's own configured extent, when it has one, constrains
    /// the same writes first, so both apply and the tighter result wins.
    pub translate_extent: Prop<Option<Extent>>,

    /// Whether nodes and edges outside the visible flow rectangle are left
    /// out of the view (default: false).
    ///
    /// The set refreshes when the viewport and nodes commit, never per frame:
    /// a native gesture moves the layers without rebuilding them, and the
    /// visible set follows the committed viewport.
    #[prop(default)]
    pub only_render_visible_elements: Prop<bool>,

    /// Whether controller-originated viewport changes animate (default:
    /// true). Gesture writes stay direct, and reduced motion is handled by
    /// the animated system.
    #[prop(default = true)]
    pub animate_viewport: Prop<bool>,

    /// The frame rate, in frames per second, the animated edges' dash
    /// march plays at (default: 30). Read live: changing it while the
    /// animation runs restarts the animation with the new timing, and the
    /// dash phase resets at that moment.
    ///
    /// A finite value above zero caps the march at that many frames per
    /// second. Zero or a negative value removes the cap: the platform then
    /// replays the dash at the display rate, which redraws the animated
    /// edges on every vsync and costs more CPU while any animated edge
    /// exists. A non-finite value (NaN or infinite) falls back to the
    /// default 30. Under reduced motion animated edges stay static, so
    /// the rate has no effect there.
    #[prop(default = DEFAULT_ANIMATED_DASH_FRAME_RATE)]
    pub animated_dash_frame_rate: Prop<f64>,

    /// Whether presses on nodes may drag them. A node's own `draggable`
    /// override wins over this global switch.
    #[prop(default = true)]
    pub nodes_draggable: Prop<bool>,

    /// Whether handles may start connections (default: true). A node's own
    /// `connectable` override wins over this global switch.
    #[prop(default = true)]
    pub nodes_connectable: Prop<bool>,

    /// Whether pressing an unselected node selects it before dragging it.
    #[prop(default = true)]
    pub select_nodes_on_drag: Prop<bool>,

    /// Whether a committed drag rounds both coordinates to `snap_grid`.
    #[prop(default)]
    pub snap_to_grid: Prop<bool>,

    /// The grid a committed node position snaps to; 15 × 15 when unset.
    pub snap_grid: Prop<Option<Point>>,

    /// The flow-space rectangle every dragged node box stays inside.
    ///
    /// The whole node box is clamped: a node stops when its right or bottom
    /// edge reaches the extent's right or bottom edge. The extent is a
    /// rectangle or two corners. A node with a parent is also clamped inside
    /// the parent's box.
    pub node_extent: Prop<Option<Extent>>,

    /// The fraction of a node's own size its `x` and `y` refer to; `{ x: 0,
    /// y: 0 }` (the top-left corner) when unset. A node's own `origin`
    /// overrides it. Read once at mount, like the canvas's zoom limits.
    pub node_origin: Prop<Option<Point>>,

    /// Whether a node drag near the canvas edge pans the view (default:
    /// true).
    ///
    /// The pointer pans the view while it rests within 40 points of an edge,
    /// and the drag keeps the node under the pointer. The pan commits with
    /// the drag, inside `translate_extent`.
    #[prop(default = true)]
    pub auto_pan_on_node_drag: Prop<bool>,

    /// Whether a connection gesture near the canvas edge pans the view
    /// (default: true).
    #[prop(default = true)]
    pub auto_pan_on_connect: Prop<bool>,

    /// Whether a selection box near the canvas edge pans the view (default:
    /// true).
    #[prop(default = true)]
    pub auto_pan_on_selection: Prop<bool>,

    /// The auto-pan speed in screen points per frame; 15 when unset.
    pub auto_pan_speed: Prop<Option<f64>>,

    /// Whether gestures track the pointer live (default: true).
    ///
    /// Turning it off keeps every gesture's commit, its events, and its
    /// native follow, and stops the auto-pan loop and the live connection
    /// target resolution.
    #[prop(default = true)]
    pub live_tracking: Prop<bool>,

    /// Whether canvas and node gestures report per-move samples (default:
    /// false).
    ///
    /// When on, raw touches are observed without claiming the gesture, so
    /// the native pan stays the only owner, and every recognized move
    /// reports through `onLiveGesture`. A node drag also carries the edges
    /// and edge labels around the dragged nodes until the commit; with it
    /// off they wait for the gesture's end. A resize previews its box every
    /// frame while it runs instead of only committing at the end. Pane pans
    /// keep the grabbed point with a growing delta; node drags and selection
    /// boxes move the point with the pointer. Connection and handle gestures
    /// are not sampled. Read once at mount, like `nodeOrigin`: toggling it
    /// later needs a remount.
    #[prop(default)]
    pub live_gestures: Prop<bool>,

    /// The rule every connection on the canvas must pass (default: strict
    /// pairing, no cap, no cycle).
    pub connection_rule: Prop<Option<ConnectionRule>>,

    /// How the in-progress connection line is drawn (default: bezier).
    #[prop(default)]
    pub connection_line_kind: Prop<ConnectionLineKind>,

    /// Defaults every edge falls back to when it sets no `kind`,
    /// `path_options`, or marker itself. Absent leaves the built-in bezier
    /// route and no markers. Read once at mount: changing it afterwards
    /// does not re-route edges — remount the canvas to apply new defaults.
    pub default_edge_options: Prop<Option<DefaultEdgeOptions>>,

    /// The ink for markers without their own color; when this prop is
    /// absent, the `nshf-marker` token, then the `muted-foreground` role.
    pub default_marker_color: Prop<Option<String>>,

    /// The in-progress line's ink, width and dash pattern; absent keeps the
    /// `muted-foreground` 1-point solid line.
    pub connection_line_style: Prop<Option<ConnectionLineStyle>>,

    /// An app renderer for the in-progress line layer. When present the
    /// built-in line is not drawn; the renderer draws in flow coordinates
    /// inside the canvas transform.
    pub connection_line_component: Prop<Option<Renderer<ConnectionLineRender>>>,

    /// Tailwind classes for the custom connection line's container.
    pub connection_line_container_class: Prop<Option<String>>,

    /// The hit radius around a target handle in points (default: 20).
    pub connection_radius: Prop<Option<f64>>,

    /// Whether pressing a source handle and then another handle connects
    /// them, without a drag (default: false).
    #[prop(default)]
    pub connect_on_click: Prop<bool>,

    /// Whether pressing a selected edge's endpoints may drag them to another
    /// handle (default: true).
    #[prop(default = true)]
    pub edges_reconnectable: Prop<bool>,

    /// The hit radius around a reconnect endpoint in points (default: 10).
    pub reconnect_radius: Prop<Option<f64>>,

    /// Whether a background drag selects a box of nodes instead of panning
    /// the view (default: false).
    ///
    /// While it is on, a background drag that starts on the pane draws the
    /// selection marquee, and viewport panning stays available through the
    /// wheel and `panOnScroll`. A drag that starts on a node that does not
    /// drag still pans the view. Toggles take effect without remounting.
    #[prop(default)]
    pub selection_on_drag: Prop<bool>,

    /// The key that turns a background drag into a box selection while it is
    /// held at the press (default: `"Shift"`). `None` turns the key off.
    #[prop(default = Some(KeySpec::single(DEFAULT_SELECTION_KEY)))]
    pub selection_key_code: Prop<Option<KeySpec>>,

    /// The modifier that toggles membership instead of replacing it (default:
    /// Meta on Apple platforms, Control elsewhere; an empty string disables
    /// it). It applies to node and edge presses and to box selection.
    pub multi_selection_key_code: Prop<Option<KeySpec>>,

    /// When set, the wheel only zooms while this modifier is held. Unset
    /// leaves zooming always available.
    pub zoom_activation_key_code: Prop<Option<KeySpec>>,

    /// When set, the wheel only pans while this modifier is held. Unset
    /// leaves panning always available.
    pub pan_activation_key_code: Prop<Option<KeySpec>>,

    /// Whether nodes are focusable stops for the keyboard and assistive
    /// technologies (default: true).
    #[prop(default = true)]
    pub nodes_focusable: Prop<bool>,

    /// Whether edges are focusable stops for the keyboard and assistive
    /// technologies (default: true).
    #[prop(default = true)]
    pub edges_focusable: Prop<bool>,

    /// Whether the canvas keeps keyboard accessibility off: no focus stops,
    /// no arrow navigation, and no announcements (default: false).
    ///
    /// The name follows the reference's prop; the negative spelling is the
    /// API contract, not a local convention (the delete key stays active).
    #[prop(default)]
    pub disable_keyboard_a11y: Prop<bool>,

    /// Whether focusing a node that lies outside the view pans it in
    /// (default: true).
    #[prop(default = true)]
    pub auto_pan_on_node_focus: Prop<bool>,

    /// The strings assistive technologies read. Absent fields keep their
    /// English defaults.
    pub aria_label_config: Prop<Option<AriaLabelConfig>>,

    /// Whether the canvas shows its default `nsh-flow` attribution (default:
    /// true). Turn it off to place a custom [`NshFlowAttribution`](crate::NshFlowAttribution)
    /// child instead.
    ///
    /// The default mark sits bottom-right, behind a default
    /// [`NshFlowMiniMap`](crate::NshFlowMiniMap) there: move one of them when both show.
    #[prop(default = true)]
    pub attribution: Prop<bool>,

    /// The corner or edge the built-in attribution sits in; bottom-right when
    /// unset.
    pub attribution_position: Prop<Option<PanelPosition>>,

    /// Receives development diagnostics, once per case and kind: an unknown
    /// node or edge type, or a parent extent on a parentless node.
    pub on_error: Prop<Option<ErrorHandler>>,

    /// How a box selection counts a node (default: partial).
    #[prop(default)]
    pub selection_mode: Prop<SelectionMode>,

    /// Whether presses may change the selection (default: true).
    ///
    /// It gates every selection interaction: node and edge presses, the pane's
    /// clearing press, box selection, and the delete key. An app-driven
    /// selection change through the controller still reports
    /// `onSelectionChange`.
    #[prop(default = true)]
    pub elements_selectable: Prop<bool>,

    /// Whether selected nodes draw above the others (default: true).
    #[prop(default = true)]
    pub elevate_nodes_on_select: Prop<bool>,

    /// How node and edge paint order is computed: `auto`, `basic` (default),
    /// or `manual`.
    #[prop(default)]
    pub z_index_mode: Prop<ZIndexMode>,

    /// Whether selected edges paint above the others (default: true).
    #[prop(default = true)]
    pub elevate_edges_on_select: Prop<bool>,

    /// The key that deletes the selected nodes and edges (default:
    /// `"Backspace"`; `"Delete"` is accepted too). `None` turns the key off.
    #[prop(default = Some(KeySpec::single(DEFAULT_DELETE_KEY)))]
    pub delete_key_code: Prop<Option<KeySpec>>,

    /// A guard asked before the delete key removes the selection; absent
    /// allows every delete. A JSX app returns `false` to veto; a Rust host
    /// uses [`BeforeDelete::native`].
    pub before_delete: Prop<Option<BeforeDelete>>,

    /// How near a press must land to a painted edge to select it, in points
    /// (default: 10).
    pub edge_interaction_width: Prop<Option<f64>>,

    /// Content the app draws for each node. Without it the fallback box
    /// shows the node's label.
    pub render_node: Prop<Option<Renderer<NodeRender>>>,

    /// The app's overlay content (controls, a minimap, a panel) above the
    /// canvas.
    pub children: Prop<Children>,
}
