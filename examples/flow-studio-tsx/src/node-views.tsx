// The node renderers registered with the canvas. A node's content reads the
// controller mirror by id, so live updates reach it without rebuilding it.
// The library frame paints the box — background, border, radius, hover,
// selection and halo all come from its nshf-node-* tokens — so this content
// draws no surface of its own: only the icon tile, label, note and status
// dot, inside the frame's padded content box. The visual surfaces never
// take presses: the node frame owns selection and dragging, and only the
// handles are interactive.
import { Text, View } from 'nsh';
import { NshFlowHandle, type NodeRender } from 'nsh-flow';
import { kindSpec, nodeKind, sourceSideOf, targetSideOf, type StudioNodeData } from './catalog';
import { handleConnectable, handleConnectableEnd, handleConnectableStart, nodeById } from './state';
import { Icon, Spinner } from './ui';

// Handles position their own dot on the node border at their registered
// anchor, so these helpers render the handle directly: no wrapper view
// positions it. The dot is out of flow, so the card's flex row lays out
// the same with or without handles. Source handles are filled dots and
// target handles are rings, and each side follows the node's
// sourcePosition/targetPosition — read from the mirror here, inside the
// JSX binding, so an inspector change moves the handle live — with the
// catalog defaults (source right, target left) when a node names none.
// Every handle also takes the connectable / connectableStart /
// connectableEnd signals from state.ts: those per-handle connection gates
// are what the Inspector toggles demonstrate, closing connections at a
// handle, at its start end, or at its drop end independently.
/** The node's per-handle hit slop override from its data, when set. */
function hitSlopOf(nodeId: string): number | undefined {
  const data = (nodeById(nodeId)?.data ?? {}) as StudioNodeData;

  return typeof data.hitSlop === 'number' ? data.hitSlop : undefined;
}

function Target(props: { node: string; id?: string }) {
  return (
    <NshFlowHandle
      node={props.node}
      hitSlop={hitSlopOf(props.node)}
      kind="target"
      variant="ring"
      position={targetSideOf(nodeById(props.node))}
      id={props.id ?? 'in'}
      connectable={handleConnectable()}
      connectableStart={handleConnectableStart()}
      connectableEnd={handleConnectableEnd()}
    />
  );
}

function Source(props: { node: string; id?: string }) {
  return (
    <NshFlowHandle
      node={props.node}
      hitSlop={hitSlopOf(props.node)}
      kind="source"
      variant="dot"
      position={sourceSideOf(nodeById(props.node))}
      id={props.id ?? 'out'}
      connectable={handleConnectable()}
      connectableStart={handleConnectableStart()}
      connectableEnd={handleConnectableEnd()}
    />
  );
}

// Two sources on one side: offsets ∓10 from the side midpoint put their
// anchors 10 points above and below the node's middle.
function BranchSources(props: { node: string }) {
  return (
    <>
      <NshFlowHandle
        node={props.node}
        hitSlop={hitSlopOf(props.node)}
        kind="source"
        variant="dot"
        position={sourceSideOf(nodeById(props.node))}
        id="yes"
        offset={-10}
        rule={{ maxConnections: 1 }}
        connectable={handleConnectable()}
        connectableStart={handleConnectableStart()}
        connectableEnd={handleConnectableEnd()}
      />
      <NshFlowHandle
        node={props.node}
        hitSlop={hitSlopOf(props.node)}
        kind="source"
        variant="dot"
        position={sourceSideOf(nodeById(props.node))}
        id="no"
        offset={10}
        rule={{ maxConnections: 1 }}
        connectable={handleConnectable()}
        connectableStart={handleConnectableStart()}
        connectableEnd={handleConnectableEnd()}
      />
    </>
  );
}

// Two targets on one side, mirrored from the branch sources.
function MergeTargets(props: { node: string }) {
  return (
    <>
      <NshFlowHandle
        node={props.node}
        hitSlop={hitSlopOf(props.node)}
        kind="target"
        variant="ring"
        position={targetSideOf(nodeById(props.node))}
        id="a"
        offset={-10}
        rule={{ maxConnections: 1 }}
        connectable={handleConnectable()}
        connectableStart={handleConnectableStart()}
        connectableEnd={handleConnectableEnd()}
      />
      <NshFlowHandle
        node={props.node}
        hitSlop={hitSlopOf(props.node)}
        kind="target"
        variant="ring"
        position={targetSideOf(nodeById(props.node))}
        id="b"
        offset={10}
        rule={{ maxConnections: 1 }}
        connectable={handleConnectable()}
        connectableStart={handleConnectableStart()}
        connectableEnd={handleConnectableEnd()}
      />
    </>
  );
}

function GroupCard(props: { node: NodeRender }) {
  const current = () => nodeById(props.node.id) ?? props.node;
  const note = () => ((current().data ?? {}) as StudioNodeData).note ?? 'subflow container';

  return (
    <View style={{ pointerEvents: 'box-none' }} class="relative h-full w-full">
      <View style={{ pointerEvents: 'none' }} class="flex-row items-center gap-1.5">
        <Icon icon={kindSpec('group').icon} size={12} class="text-muted-foreground" />
        <Text class="text-xs font-medium text-foreground">{current().label ?? 'Group'}</Text>
        <View class="flex-1" />
        <Text class="text-xs text-muted-foreground">{note()}</Text>
      </View>
    </View>
  );
}

/** The content of every node kind, registered one renderer per kind. */
export function NodeCard(props: { node: NodeRender }) {
  const current = () => nodeById(props.node.id) ?? props.node;
  const kind = nodeKind(props.node);
  const spec = kindSpec(kind);
  const data = () => (current().data ?? {}) as StudioNodeData;
  const running = () => data().running === true;

  if (kind === 'group') return <GroupCard node={props.node} />;

  // The registry demo kind reads differently inside the same frame: a
  // centered label pill with no icon tile and no note line.
  if (kind === 'badge') {
    return (
      <View
        style={{ pointerEvents: 'box-none' }}
        class="relative w-full flex-1 flex-row items-center justify-center gap-1.5"
      >
        <View
          style={{ pointerEvents: 'none' }}
          class="flex-row items-center gap-1 rounded-full bg-muted px-2 py-0.5"
        >
          <Icon icon={spec.icon} size={12} class="text-muted-foreground" />
          <Text class="text-xs font-medium text-foreground">{current().label ?? spec.label}</Text>
        </View>
        {running() ? (
          <View style={{ pointerEvents: 'none' }}>
            <Spinner size={12} class="text-primary" />
          </View>
        ) : null}
        <Target node={props.node.id} />
        <Source node={props.node.id} />
      </View>
    );
  }

  return (
    <View
      style={{ pointerEvents: 'box-none' }}
      class="relative w-full flex-1 flex-row items-center gap-1.5"
    >
      <View
        style={{ pointerEvents: 'none' }}
        class="size-5 items-center justify-center rounded-sm bg-muted text-muted-foreground"
      >
        <Icon icon={spec.icon} size={12} class="text-muted-foreground" />
      </View>
      <View style={{ pointerEvents: 'none' }} class="min-w-0 flex-1 flex-col">
        <Text class="truncate text-xs font-medium text-foreground">
          {current().label ?? spec.label}
        </Text>
        <Text class="truncate text-xs text-muted-foreground">{data().note ?? spec.hint}</Text>
      </View>
      {running() ? (
        <View style={{ pointerEvents: 'none' }}>
          <Spinner size={12} class="text-primary" />
        </View>
      ) : null}

      {kind === 'trigger' ? <Source node={props.node.id} /> : null}
      {kind === 'branch' ? (
        <>
          <Target node={props.node.id} />
          <BranchSources node={props.node.id} />
        </>
      ) : null}
      {kind === 'merge' ? (
        <>
          <MergeTargets node={props.node.id} />
          <Source node={props.node.id} />
        </>
      ) : null}
      {kind === 'hub' ? (
        <>
          <NshFlowHandle
            node={props.node.id}
            hitSlop={hitSlopOf(props.node.id)}
            kind="target"
            variant="ring"
            position="top"
            id="in-top"
            connectable={handleConnectable()}
            connectableStart={handleConnectableStart()}
            connectableEnd={handleConnectableEnd()}
          />
          <NshFlowHandle
            node={props.node.id}
            hitSlop={hitSlopOf(props.node.id)}
            kind="target"
            variant="ring"
            position="left"
            id="in"
            connectable={handleConnectable()}
            connectableStart={handleConnectableStart()}
            connectableEnd={handleConnectableEnd()}
          />
          <NshFlowHandle
            node={props.node.id}
            hitSlop={hitSlopOf(props.node.id)}
            kind="source"
            variant="dot"
            position="right"
            id="out"
            connectable={handleConnectable()}
            connectableStart={handleConnectableStart()}
            connectableEnd={handleConnectableEnd()}
          />
          <NshFlowHandle
            node={props.node.id}
            hitSlop={hitSlopOf(props.node.id)}
            kind="source"
            variant="dot"
            position="bottom"
            id="out-bottom"
            connectable={handleConnectable()}
            connectableStart={handleConnectableStart()}
            connectableEnd={handleConnectableEnd()}
          />
        </>
      ) : null}
      {kind !== 'trigger' && kind !== 'branch' && kind !== 'merge' && kind !== 'hub' ? (
        <>
          <Target node={props.node.id} />
          <Source node={props.node.id} />
        </>
      ) : null}
    </View>
  );
}
