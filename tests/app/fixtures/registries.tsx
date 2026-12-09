// The registries canvas: the custom node and edge renderers with the
// on-demand items.

import { Text, View, mount, signal } from 'nsh';
import { Window } from 'nsh/desktop';
import { Controller, NshFlowEdgeType, NshFlowNodeType } from 'nsh-flow';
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

const REGISTRY_NODE_ID = 'g1';
const REGISTRY_EDGE_ID = 'gallery-edge-demo';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);
const registryReadout = signal('custom nodes: none · custom edges: none');

function refreshRegistryReadout(): void {
  const nodes = flow
    .getNodes()
    .filter((node) => node.kind === 'gallery-node')
    .map((node) => node.id);
  const edges = flow
    .getEdges()
    .filter((edge) => edge.edgeType === 'gallery-edge')
    .map((edge) => edge.id);

  registryReadout.set(
    `custom nodes: ${nodes.join(', ') || 'none'} · custom edges: ${edges.join(', ') || 'none'}`,
  );
}

function RegistriesFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <View class="flex-row flex-wrap items-center gap-2">
        {textAction({
          testID: 'registry-add-node',
          label: 'Add node',
          onPress: () => {
            flow.addNodes([
              {
                id: REGISTRY_NODE_ID,
                x: 640,
                y: 240,
                width: NODE_WIDTH,
                height: NODE_HEIGHT,
                selected: false,
                label: 'Gallery node',
                kind: 'gallery-node',
                data: { label: 'Gallery node' },
              },
            ]);
            refreshRegistryReadout();
          },
        })}
        {textAction({
          testID: 'registry-add-edge',
          label: 'Add edge',
          onPress: () => {
            flow.addEdges([
              {
                id: REGISTRY_EDGE_ID,
                source: REGISTRY_NODE_ID,
                sourceHandle: 'out',
                target: 'c',
                targetHandle: 'in',
                selected: false,
                kind: 'straight',
                edgeType: 'gallery-edge',
                data: null,
              },
            ]);
            refreshRegistryReadout();
          },
        })}
      </View>
      {readout('registry-readout', () => registryReadout())}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} sink={sink}>
          <NshFlowNodeType
            kind="gallery-node"
            render={(node) => (
              <View class="h-full flex-col items-center justify-center gap-0.5">
                <Text class="text-card-foreground text-sm font-medium">Gallery node</Text>
                <Text class="text-muted-foreground text-xs">{node.id}</Text>
              </View>
            )}
          />
          <NshFlowEdgeType
            kind="gallery-edge"
            render={(edge) => (
              <Text class="text-muted-foreground text-xs">Gallery edge {edge.id}</Text>
            )}
          />
        </FlowCanvas>
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <RegistriesFixture />
  </Window>
));
