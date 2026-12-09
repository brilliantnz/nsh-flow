// The edge-options canvas: the in-progress line kind, the pairing mode and
// one demo edge carrying the toggled flags.

import { Text, View, mount, signal } from 'nsh';
import { Window } from 'nsh/desktop';
import { Controller, type ConnectionLineKind, type ConnectionMode } from 'nsh-flow';
import {
  FlowCanvas,
  createEdges,
  createNodes,
  createSink,
  actionButton,
  readout,
  textAction,
} from './shared';

const OPTION_EDGE_ID = 'option-edge';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);
const connectionLineKind = signal<ConnectionLineKind>('bezier');
const connectionMode = signal<ConnectionMode>('strict');
const edgesReconnectable = signal(true);
const optionEdgeReadout = signal('line bezier · mode strict · reconnect on · demo edge: none');

function refreshOptionEdgeReadout(): void {
  const edge = flow.getEdge(OPTION_EDGE_ID);
  const line = `line ${connectionLineKind()}`;
  const mode = `mode ${connectionMode()}`;
  const reconnect = `reconnect ${edgesReconnectable() ? 'on' : 'off'}`;

  if (!edge) {
    optionEdgeReadout.set(`${line} · ${mode} · ${reconnect} · demo edge: none`);

    return;
  }

  optionEdgeReadout.set(
    [
      line,
      mode,
      reconnect,
      `edge ${edge.id}`,
      `selectable ${(edge.selectable ?? true) ? 'on' : 'off'}`,
    ].join(' · '),
  );
}

function EdgeOptionsFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <View class="flex-row flex-wrap items-center gap-2">
        {actionButton({
          testID: 'option-line',
          onPress: () => {
            const kinds: ConnectionLineKind[] = [
              'bezier',
              'straight',
              'step',
              'smoothStep',
              'simpleBezier',
            ];
            connectionLineKind.update(
              (current) => kinds[(kinds.indexOf(current) + 1) % kinds.length],
            );
            refreshOptionEdgeReadout();
          },
          children: (
            <Text class="text-secondary-foreground text-sm">Line: {connectionLineKind()}</Text>
          ),
        })}
        {actionButton({
          testID: 'option-mode',
          onPress: () => {
            connectionMode.update((current) => (current === 'strict' ? 'loose' : 'strict'));
            refreshOptionEdgeReadout();
          },
          children: <Text class="text-secondary-foreground text-sm">Mode: {connectionMode()}</Text>,
        })}
        {textAction({
          testID: 'option-add-edge',
          label: 'Add demo edge',
          primary: true,
          onPress: () => {
            flow.addEdges([
              {
                id: OPTION_EDGE_ID,
                source: 'a',
                sourceHandle: 'out',
                target: 'd',
                targetHandle: 'in',
                selected: false,
                kind: 'bezier',
                label: 'Option edge',
                pathOptions: { curvature: 0.4, center: { x: 400, y: 220 } },
                markerEnd: { kind: 'arrowClosed', width: 20, height: 14 },
                edgeType: 'gallery-edge',
                data: { note: 'option demo' },
                labelShowBg: true,
                labelBgPadding: 6,
                labelBgRadius: 4,
                interactionWidth: 24,
                zIndex: 1,
                ariaLabel: 'Option demo edge',
                ariaRole: 'listitem',
              },
            ]);
            refreshOptionEdgeReadout();
          },
        })}
        {textAction({
          testID: 'option-selectable',
          label: 'Selectable',
          onPress: () => {
            const edge = flow.getEdge(OPTION_EDGE_ID);

            if (!edge) {
              return;
            }

            const current = edge.selectable ?? true;
            flow.updateEdge(OPTION_EDGE_ID, { selectable: !current });
            refreshOptionEdgeReadout();
          },
        })}
      </View>
      {readout('option-readout', () => optionEdgeReadout())}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas
          flow={flow}
          sink={sink}
          connectionRule={{ maxConnections: 2, mode: connectionMode() }}
          connectionLineKind={connectionLineKind()}
          edgesReconnectable={edgesReconnectable()}
          connectionRadius={28}
          reconnectRadius={14}
          connectionLineContainerClass="opacity-80"
        />
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <EdgeOptionsFixture />
  </Window>
));
