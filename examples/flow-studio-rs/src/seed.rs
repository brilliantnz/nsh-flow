//! The graph the studio opens with: a small workflow with every route kind,
//! labelled branch edges, a custom edge type, and one subflow group.
//!
//! Layout: five columns on shared spines (start; filter/transform; branch;
//! notify/ticket; merge with Archive directly below it) across three rows.
//! Column pitch accounts for the fitted widths `load_seed` writes (the
//! widest node needs ~200), so neighbours keep a clear gap instead of
//! crowding. Below the main story, a dispatcher cluster shows anchors on
//! all four sides: a schedule dropping in from the top, a manual start
//! from the left, and exits right and down to warehouse and audit log.

use nsh_flow::{
    ControllerEdge, ControllerNode, EdgeKind, EdgeMarker, EdgePathOptions, MarkerType, NodeExtent,
};

use crate::catalog::{NodeKind, StudioNodeData, controller_node};

/// One seeded node: the catalog kind and note in its data, the label beside
/// it (the controller mirrors the label into the data itself).
#[allow(
    clippy::too_many_arguments,
    reason = "mirrors a TSX seed object literal"
)]
fn seeded(
    id: &str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    label: &str,
    kind: NodeKind,
    note: &str,
) -> ControllerNode {
    controller_node(
        id,
        x,
        y,
        Some(width),
        Some(height),
        label,
        false,
        StudioNodeData {
            studio_kind: Some(kind),
            note: Some(note.to_owned()),
            ..StudioNodeData::default()
        }
        .encode(),
    )
}

/// The fifteen nodes the studio opens with.
pub(crate) fn seed_nodes() -> Vec<ControllerNode> {
    let mut nodes = vec![
        seeded(
            "start",
            0.0,
            96.0,
            198.0,
            44.0,
            "Webhook",
            NodeKind::Trigger,
            "POST /hooks/orders",
        ),
        seeded(
            "filter",
            224.0,
            0.0,
            175.0,
            44.0,
            "Rate limit",
            NodeKind::Filter,
            "drop duplicates",
        ),
        seeded(
            "transform",
            224.0,
            192.0,
            152.0,
            44.0,
            "Normalize",
            NodeKind::Transform,
            "map payload",
        ),
        seeded(
            "branch",
            448.0,
            96.0,
            159.0,
            52.0,
            "Route by team",
            NodeKind::Branch,
            "team = core?",
        ),
        seeded(
            "notify",
            672.0,
            0.0,
            142.0,
            44.0,
            "Notify Slack",
            NodeKind::Action,
            "#alerts",
        ),
        seeded(
            "ticket",
            672.0,
            192.0,
            149.0,
            44.0,
            "Create ticket",
            NodeKind::Action,
            "queue: ops",
        ),
        seeded(
            "merge",
            896.0,
            96.0,
            142.0,
            52.0,
            "Join results",
            NodeKind::Merge,
            "union",
        ),
        seeded(
            "done",
            896.0,
            192.0,
            136.0,
            44.0,
            "Archive",
            NodeKind::Action,
            "S3 archive",
        ),
        seeded(
            "group-1",
            672.0,
            288.0,
            300.0,
            140.0,
            "Retry policy",
            NodeKind::Group,
            "subflow container",
        ),
    ];

    let mut retry = seeded(
        "retry",
        24.0,
        40.0,
        136.0,
        44.0,
        "Retry",
        NodeKind::Action,
        "max 3 tries",
    );
    retry.parent_id = Some("group-1".to_owned());
    retry.extent = Some(NodeExtent::Parent);
    retry.expand_parent = true;
    nodes.push(retry);

    // Four-sided anchor showcase: the hub takes entries from above and the
    // left, and exits right and down. Satellites name their handle sides in
    // data so the demo edges leave and enter through the intended faces.
    let mut schedule = seeded(
        "schedule",
        423.0,
        380.0,
        136.0,
        44.0,
        "Schedule",
        NodeKind::Trigger,
        "cron 09:00",
    );
    schedule.data = StudioNodeData {
        studio_kind: Some(NodeKind::Trigger),
        note: Some("cron 09:00".to_owned()),
        source_position: Some(nsh_flow::HandleSide::Bottom),
        ..StudioNodeData::default()
    }
    .encode();
    nodes.push(schedule);

    nodes.push(seeded(
        "manual",
        180.0,
        524.0,
        149.0,
        44.0,
        "Manual",
        NodeKind::Action,
        "form submit",
    ));
    nodes.push(seeded(
        "hub",
        404.0,
        520.0,
        175.0,
        52.0,
        "Dispatcher",
        NodeKind::Hub,
        "4-sided anchors",
    ));
    nodes.push(seeded(
        "warehouse",
        628.0,
        524.0,
        152.0,
        44.0,
        "Warehouse",
        NodeKind::Action,
        "queue: stock",
    ));

    let mut audit = seeded(
        "audit",
        412.0,
        632.0,
        159.0,
        44.0,
        "Audit log",
        NodeKind::Action,
        "log every run",
    );
    audit.data = StudioNodeData {
        studio_kind: Some(NodeKind::Action),
        note: Some("log every run".to_owned()),
        target_position: Some(nsh_flow::HandleSide::Top),
        ..StudioNodeData::default()
    }
    .encode();
    nodes.push(audit);

    nodes
}

/// One seeded edge with the studio's common shape.
fn seeded_edge(
    id: &str,
    source: &str,
    source_handle: &str,
    target: &str,
    target_handle: &str,
    kind: EdgeKind,
) -> ControllerEdge {
    ControllerEdge {
        id: id.to_owned(),
        source: source.to_owned(),
        source_handle: Some(source_handle.to_owned()),
        target: target.to_owned(),
        target_handle: Some(target_handle.to_owned()),
        kind: Some(kind),
        ..ControllerEdge::default()
    }
}

/// A marker of `kind` with no per-edge sizing or ink.
fn marker(kind: MarkerType) -> Option<EdgeMarker> {
    Some(EdgeMarker {
        kind,
        color: None,
        width: None,
        height: None,
        stroke_width: None,
    })
}

/// The fourteen edges the studio opens with, covering all five route kinds
/// and both marker shapes.
pub(crate) fn seed_edges() -> Vec<ControllerEdge> {
    let mut first = seeded_edge(
        "start-filter",
        "start",
        "out",
        "filter",
        "in",
        EdgeKind::Bezier,
    );
    first.marker_end = marker(MarkerType::ArrowClosed);
    first.label = Some("event".to_owned());

    let mut filter_branch = seeded_edge(
        "filter-branch",
        "filter",
        "out",
        "branch",
        "in",
        EdgeKind::Step,
    );
    filter_branch.path_options = Some(EdgePathOptions {
        offset: Some(18.0),
        ..EdgePathOptions::default()
    });

    let mut transform_branch = seeded_edge(
        "transform-branch",
        "transform",
        "out",
        "branch",
        "in",
        EdgeKind::SmoothStep,
    );
    transform_branch.path_options = Some(EdgePathOptions {
        border_radius: Some(8.0),
        offset: Some(18.0),
        step_position: Some(0.3),
        ..EdgePathOptions::default()
    });

    let mut branch_notify = seeded_edge(
        "branch-notify",
        "branch",
        "yes",
        "notify",
        "in",
        EdgeKind::Bezier,
    );
    branch_notify.marker_end = marker(MarkerType::Arrow);
    branch_notify.label = Some("yes".to_owned());

    let mut branch_ticket = seeded_edge(
        "branch-ticket",
        "branch",
        "no",
        "ticket",
        "in",
        EdgeKind::SimpleBezier,
    );
    branch_ticket.label = Some("no".to_owned());

    let mut notify_merge = seeded_edge(
        "notify-merge",
        "notify",
        "out",
        "merge",
        "a",
        EdgeKind::Bezier,
    );
    notify_merge.marker_end = marker(MarkerType::ArrowClosed);

    // The one explicitly sized marker: 28x28 shows the per-edge sizing the
    // inspector edits, against the kind-only defaults everywhere else.
    let mut merge_done = seeded_edge(
        "merge-done",
        "merge",
        "out",
        "done",
        "in",
        EdgeKind::SmoothStep,
    );
    merge_done.animated = true;
    merge_done.marker_end = Some(EdgeMarker {
        kind: MarkerType::ArrowClosed,
        color: None,
        width: Some(28.0),
        height: Some(28.0),
        stroke_width: Some(1.5),
    });

    let mut sched_hub = seeded_edge(
        "sched-hub",
        "schedule",
        "out",
        "hub",
        "in-top",
        EdgeKind::Bezier,
    );
    sched_hub.marker_end = Some(EdgeMarker {
        kind: MarkerType::ArrowClosed,
        color: Some("#f472b6".to_owned()),
        width: None,
        height: None,
        stroke_width: None,
    });

    let mut manual_hub = seeded_edge(
        "manual-hub",
        "manual",
        "out",
        "hub",
        "in",
        EdgeKind::Straight,
    );
    manual_hub.marker_end = marker(MarkerType::ArrowClosed);

    let mut hub_warehouse = seeded_edge(
        "hub-warehouse",
        "hub",
        "out",
        "warehouse",
        "in",
        EdgeKind::Bezier,
    );
    hub_warehouse.marker_end = marker(MarkerType::Arrow);

    let mut hub_audit = seeded_edge(
        "hub-audit",
        "hub",
        "out-bottom",
        "audit",
        "in",
        EdgeKind::Step,
    );
    hub_audit.marker_end = marker(MarkerType::ArrowClosed);

    vec![
        first,
        seeded_edge(
            "start-transform",
            "start",
            "out",
            "transform",
            "in",
            EdgeKind::Straight,
        ),
        filter_branch,
        transform_branch,
        branch_notify,
        branch_ticket,
        notify_merge,
        seeded_edge(
            "ticket-merge",
            "ticket",
            "out",
            "merge",
            "b",
            EdgeKind::Step,
        ),
        merge_done,
        seeded_edge("done-retry", "done", "out", "retry", "in", EdgeKind::Bezier),
        sched_hub,
        manual_hub,
        hub_warehouse,
        hub_audit,
    ]
}
