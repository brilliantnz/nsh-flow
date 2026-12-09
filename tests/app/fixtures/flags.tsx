// The item-flags canvas: a demo node and edge carrying the toggled gates.

import { View, mount, signal } from 'nsh';
import { Window } from 'nsh/desktop';
import { Controller } from 'nsh-flow';
import {
  FlowCanvas,
  NODE_HEIGHT,
  NODE_WIDTH,
  createEdges,
  createNodes,
  createSink,
  readout,
  textAction,
} from './shared';

const FLAG_NODE_ID = 'flag-node';
const FLAG_EDGE_ID = 'flag-edge';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);
const flagNodeReadout = signal('demo node: none');
const flagEdgeReadout = signal('demo edge: none');

function booleanText(value: boolean): string {
  return value ? 'on' : 'off';
}

function refreshFlagNodeReadout(): void {
  const node = flow.getNode(FLAG_NODE_ID);

  if (!node) {
    flagNodeReadout.set('demo node: none');

    return;
  }

  flagNodeReadout.set(
    [
      `node ${node.id}`,
      `at ${Math.round(node.x)},${Math.round(node.y)}`,
      `kind ${node.kind ?? '-'}`,
      `hidden ${booleanText(node.hidden ?? false)}`,
      `connectable ${booleanText(node.connectable ?? true)}`,
      `selectable ${booleanText(node.selectable ?? true)}`,
      `focusable ${booleanText(node.focusable ?? true)}`,
      `draggable ${booleanText(node.draggable ?? true)}`,
      `z ${node.zIndex ?? 0}`,
      `source ${node.sourcePosition ?? '-'}`,
      `target ${node.targetPosition ?? '-'}`,
      `aria ${node.ariaLabel ?? '-'}`,
      `role ${node.ariaRole ?? '-'}`,
      `data ${JSON.stringify(node.data ?? null)}`,
    ].join(' · '),
  );
}

function refreshFlagEdgeReadout(): void {
  const edge = flow.getEdge(FLAG_EDGE_ID);

  if (!edge) {
    flagEdgeReadout.set('demo edge: none');

    return;
  }

  flagEdgeReadout.set(
    [
      `edge ${edge.id}`,
      `hidden ${booleanText(edge.hidden ?? false)}`,
      `selectable ${booleanText(edge.selectable ?? true)}`,
      `deletable ${booleanText(edge.deletable ?? true)}`,
      `focusable ${booleanText(edge.focusable ?? true)}`,
      `reconnectable ${booleanText(edge.reconnectable ?? true)}`,
      `animated ${booleanText(edge.animated ?? false)}`,
      `labelBg ${booleanText(edge.labelShowBg ?? true)}`,
      `padding ${edge.labelBgPadding ?? 4}`,
      `radius ${edge.labelBgRadius ?? 2}`,
      `interaction ${edge.interactionWidth ?? 20}`,
      `z ${edge.zIndex ?? 0}`,
      `aria ${edge.ariaLabel ?? '-'}`,
      `role ${edge.ariaRole ?? '-'}`,
      `type ${edge.edgeType ?? '-'}`,
      `data ${JSON.stringify(edge.data ?? null)}`,
    ].join(' · '),
  );
}

function FlagsFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <View class="flex-row flex-wrap items-center gap-2">
        {textAction({
          testID: 'flag-add',
          label: 'Add demo items',
          primary: true,
          onPress: () => {
            flow.addNodes([
              {
                id: FLAG_NODE_ID,
                x: 640,
                y: 80,
                width: NODE_WIDTH,
                height: NODE_HEIGHT,
                selected: false,
                label: 'Flag node',
                kind: 'flag-kind',
                zIndex: 2,
                sourcePosition: 'right',
                targetPosition: 'left',
                ariaLabel: 'Flag demo node',
                ariaRole: 'group',
                data: { role: 'demo' },
              },
            ]);
            flow.addEdges([
              {
                id: FLAG_EDGE_ID,
                source: FLAG_NODE_ID,
                sourceHandle: 'out',
                target: 'c',
                targetHandle: 'in',
                selected: false,
                kind: 'straight',
                label: 'Flag edge',
                data: { weight: 3 },
                interactionWidth: 18,
                zIndex: 2,
                animated: true,
                labelShowBg: true,
                labelBgPadding: 6,
                labelBgRadius: 4,
                ariaLabel: 'Flag demo edge',
                ariaRole: 'listitem',
                edgeType: 'flag-edge',
              },
            ]);
            refreshFlagNodeReadout();
            refreshFlagEdgeReadout();
          },
        })}
        {textAction({
          testID: 'flag-node-hidden',
          label: 'Node hidden',
          onPress: () => {
            const node = flow.getNode(FLAG_NODE_ID);

            if (!node) {
              return;
            }

            flow.updateNode(FLAG_NODE_ID, { hidden: !(node.hidden ?? false) });
            refreshFlagNodeReadout();
          },
        })}
        {textAction({
          testID: 'flag-edge-animated',
          label: 'Edge animated',
          onPress: () => {
            const edge = flow.getEdge(FLAG_EDGE_ID);

            if (!edge) {
              return;
            }

            flow.updateEdge(FLAG_EDGE_ID, { animated: !(edge.animated ?? false) });
            refreshFlagEdgeReadout();
          },
        })}
      </View>
      {readout('flag-node-readout', () => flagNodeReadout())}
      {readout('flag-edge-readout', () => flagEdgeReadout())}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} sink={sink} />
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <FlagsFixture />
  </Window>
));
