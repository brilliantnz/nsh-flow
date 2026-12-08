// The node renderers registered with the canvas. A node's content reads the
// controller mirror by id, so live updates reach it without rebuilding it.
// The visual surfaces never take presses: the node frame owns selection and
// dragging, and only the handles are interactive.
import { Text, View } from 'nsh';
import { NshFlowHandle, type NodeRender } from 'nsh-flow';
import { kindSpec, nodeKind } from './catalog';
import { nodeById } from './state';
import { Icon } from './ui';

interface NodeData {
  note?: string;
  running?: boolean;
  runs?: number;
}

function Target(props: { node: string; id?: string }) {
  return (
    <View class="absolute top-1/2 left-0 -translate-y-1/2">
      <NshFlowHandle node={props.node} kind="target" position="left" id={props.id ?? 'in'} />
    </View>
  );
}

function Source(props: { node: string; id?: string }) {
  return (
    <View class="absolute top-1/2 right-0 -translate-y-1/2">
      <NshFlowHandle node={props.node} kind="source" position="right" id={props.id ?? 'out'} />
    </View>
  );
}

// Two sources on one side: the registered centers sit at midpoint ∓ 10, which
// is 12 and 32 from the top of a 52-point node.
function BranchSources(props: { node: string }) {
  return (
    <View>
      <View class="absolute top-3 right-0">
        <NshFlowHandle
          node={props.node}
          kind="source"
          position="right"
          id="yes"
          offset={-10}
          rule={{ maxConnections: 1 }}
        />
      </View>
      <View class="absolute top-8 right-0">
        <NshFlowHandle
          node={props.node}
          kind="source"
          position="right"
          id="no"
          offset={10}
          rule={{ maxConnections: 1 }}
        />
      </View>
    </View>
  );
}

// Two targets on one side, mirrored from the branch sources.
function MergeTargets(props: { node: string }) {
  return (
    <View>
      <View class="absolute top-3 left-0">
        <NshFlowHandle
          node={props.node}
          kind="target"
          position="left"
          id="a"
          offset={-10}
          rule={{ maxConnections: 1 }}
        />
      </View>
      <View class="absolute top-8 left-0">
        <NshFlowHandle
          node={props.node}
          kind="target"
          position="left"
          id="b"
          offset={10}
          rule={{ maxConnections: 1 }}
        />
      </View>
    </View>
  );
}

function GroupCard(props: { node: NodeRender }) {
  const current = () => nodeById(props.node.id) ?? props.node;
  const selected = () => current().selected;
  const note = () => ((current().data ?? {}) as NodeData).note ?? 'subflow';

  return (
    <View style={{ pointerEvents: 'box-none' }} class="relative h-full w-full">
      <View
        style={{ pointerEvents: 'none' }}
        class={`absolute inset-0 rounded-(--radius) border border-dashed ${
          selected() ? 'border-primary bg-primary/5' : 'border-border bg-muted/30'
        }`}
      />
      <View style={{ pointerEvents: 'none' }} class="flex-row items-center gap-1.5 px-2 py-1">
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
  const data = () => (current().data ?? {}) as NodeData;
  const selected = () => current().selected;
  const running = () => data().running === true;

  if (kind === 'group') return <GroupCard node={props.node} />;

  return (
    <View
      style={{ pointerEvents: 'box-none' }}
      class="relative h-full w-full flex-row items-center gap-1.5 px-2"
    >
      <View
        style={{ pointerEvents: 'none' }}
        class={`absolute inset-0 rounded-(--radius) border bg-card ${
          selected() ? 'border-primary ring-1 ring-primary/30' : 'border-border'
        } ${running() ? 'shadow-md' : ''}`}
      />
      <View
        style={{ pointerEvents: 'none' }}
        class={`absolute top-0 left-0 h-full w-0.5 rounded-l-(--radius) ${
          running() ? 'bg-primary' : 'bg-muted-foreground/40'
        }`}
      />
      <View
        style={{ pointerEvents: 'none' }}
        class={`size-5 items-center justify-center rounded-sm ${
          running() ? 'bg-primary/15' : 'bg-muted'
        }`}
      >
        <Icon
          icon={spec.icon}
          size={12}
          class={running() ? 'text-primary' : 'text-muted-foreground'}
        />
      </View>
      <View style={{ pointerEvents: 'none' }} class="min-w-0 flex-1 flex-col">
        <Text class="truncate text-xs font-medium text-card-foreground">
          {current().label ?? spec.label}
        </Text>
        <Text class="truncate text-xs text-muted-foreground">{data().note ?? spec.hint}</Text>
      </View>
      <If when={running()}>
        <View style={{ pointerEvents: 'none' }} class="size-1.5 rounded-full bg-primary" />
      </If>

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
      {kind !== 'trigger' && kind !== 'branch' && kind !== 'merge' ? (
        <>
          <Target node={props.node.id} />
          <Source node={props.node.id} />
        </>
      ) : null}
    </View>
  );
}
