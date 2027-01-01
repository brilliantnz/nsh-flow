// The inspector: selection details, canvas options, the theme lab, and the
// capability demos. It is the product's control surface for the whole library.
import { colorScheme, Scroll, setColorScheme, Text, View, type JSX } from 'nsh';
import type { HandleSide, LabelCollision } from 'nsh-flow';
import {
  NshFlowView,
  type EdgeRender,
  type NodeRender,
  type PanelPosition,
  type PanOnScrollMode,
} from 'nsh-flow';
import {
  EDGE_ROUTE_OPTIONS,
  NODE_KINDS,
  kindSpec,
  nodeKind,
  type EdgeRoute,
  type StudioNodeData,
} from './catalog';
import { clearEvents } from './events';
import { runStatus, runStep, startRun, stepRun, stopRun } from './run';
import {
  addAllKinds,
  addCrowdedLabels,
  addNode,
  addWireEdge,
  autoPanOnConnect,
  autoPanOnNodeDrag,
  autoPanOnSelection,
  captureSnapshot,
  canvasCenterText,
  clearMarkers,
  connectOnClick,
  allowCycles,
  connectionRadius,
  customConnectionLine,
  connectionLineKind,
  connectionMode,
  deleteKeyCode,
  demoViewport,
  culling,
  cycleMarker,
  dashFrameRate,
  deleteSelected,
  duplicateSelected,
  edges,
  edgesReconnectable,
  elevateEdges,
  elevateNodes,
  elementsSelectable,
  extentEnabled,
  fitGraph,
  fitNodeWidth,
  flow,
  gridVariant,
  groupSelected,
  inspectorTab,
  INSPECTOR_WIDTH,
  interactive,
  labelCollision,
  liveTracking,
  maxConnections,
  minimapInversePan,
  minimapZoomStep,
  multiSelectionKeyCode,
  liveDrag,
  nodeById,
  nodeHandlePosition,
  noteViewportGesture,
  nodesConnectable,
  nodesDraggable,
  panOnDrag,
  panOnScroll,
  panOnScrollMode,
  probeController,
  probeText,
  protectStart,
  restoreSnapshot,
  resetGraph,
  reverseEdge,
  reconnectRadius,
  selectEdge,
  selectedEdge,
  selectedNode,
  selectionMode,
  selectionOnDrag,
  selectionKeyCode,
  selectionText,
  seedSubflow,
  setEdgeCenterAxis,
  setEdgePathOption,
  setMarkerDimension,
  setMarkerColor,
  setNodeHandlePosition,
  showMinimapEdges,
  showFitButton,
  showInteractiveButton,
  showResizeControls,
  showZoomButtons,
  statusPanelPosition,
  translateExtentOn,
  snapEnabled,
  snapshotText,
  spreadEdgeRoutes,
  stats,
  themeEdgeWidth,
  themeGridGap,
  themeName,
  themeRadius,
  chooseTheme,
  tuneTheme,
  verboseEvents,
  viewport,
  zIndexMode,
  zoomOnDoubleClick,
  zoomOnScroll,
  type InspectorTab,
} from './state';
import {
  Badge,
  Button,
  Chip,
  Divider,
  Empty,
  Icon,
  ListItem,
  Metric,
  NumberField,
  Section,
  Segmented,
  SelectField,
  TabBar,
  TextInput,
  Toggle,
} from './ui';

const TABS: { value: InspectorTab; label: string }[] = [
  { value: 'inspect', label: 'Inspect' },
  { value: 'canvas', label: 'Canvas' },
  { value: 'theme', label: 'Theme' },
  { value: 'demos', label: 'Demos' },
];

const SIDE_OPTIONS: { value: HandleSide; label: string }[] = [
  { value: 'left', label: 'Left' },
  { value: 'right', label: 'Right' },
  { value: 'top', label: 'Top' },
  { value: 'bottom', label: 'Bottom' },
];

const RADIUS_OPTIONS = [
  { value: '0.25rem', label: 'Tight' },
  { value: '0.375rem', label: 'Compact' },
  { value: '0.5rem', label: 'Soft' },
  { value: '0.625rem', label: 'Round' },
];

const EDGE_WIDTH_OPTIONS = [
  { value: '1px', label: 'Hairline' },
  { value: '1.5px', label: 'Fine' },
  { value: '2px', label: 'Regular' },
  { value: '3px', label: 'Heavy' },
];

const GRID_GAP_OPTIONS = [
  { value: '12px', label: '12' },
  { value: '16px', label: '16' },
  { value: '20px', label: '20' },
  { value: '24px', label: '24' },
];

const CONNECTION_LINE_OPTIONS: {
  value: 'bezier' | 'straight' | 'step' | 'smoothStep' | 'simpleBezier';
  label: string;
}[] = [
  { value: 'bezier', label: 'Bezier' },
  { value: 'straight', label: 'Straight' },
  { value: 'step', label: 'Step' },
  { value: 'smoothStep', label: 'Smooth' },
  { value: 'simpleBezier', label: 'Simple' },
];

const EDGE_TYPE_OPTIONS = [
  { value: 'default', label: 'Default' },
  { value: 'wire', label: 'Wire tag' },
];

const SWATCHES = [
  { label: 'primary', class: 'bg-primary' },
  { label: 'bg', class: 'bg-background' },
  { label: 'card', class: 'bg-card' },
  { label: 'muted', class: 'bg-muted' },
  { label: 'accent', class: 'bg-accent' },
  { label: 'border', class: 'bg-border' },
  { label: 'success', class: 'bg-success' },
  { label: 'warning', class: 'bg-warning' },
  { label: 'destructive', class: 'bg-destructive' },
];

function FieldRow(props: { label: string; children?: JSX.Element }) {
  return (
    <View class="flex-row items-center gap-2">
      <Text class="w-14 shrink-0 text-xs text-muted-foreground">{props.label}</Text>
      <View class="min-w-0 flex-1 flex-row items-center gap-2">{props.children}</View>
    </View>
  );
}

function Value(props: { label: string; value: string; mono?: boolean }) {
  return (
    <View class="flex-row items-center gap-2">
      <Text class="w-14 shrink-0 text-xs text-muted-foreground">{props.label}</Text>
      <View selectable class="min-w-0 flex-1">
        <Text
          class={`truncate text-xs text-foreground tabular-nums ${props.mono ? 'font-mono' : ''}`}
        >
          {props.value}
        </Text>
      </View>
    </View>
  );
}

function nodeNote(): string {
  const node = selectedNode();
  const data = (node?.data ?? {}) as { note?: string };

  return data.note ?? '';
}

function NodeInspector() {
  const node = () => selectedNode();
  const id = () => node()?.id ?? '';
  // A running drag reports its own positions, so the box readout tracks the
  // gesture before the commit.
  const position = () => {
    const live = liveDrag();
    const current = node();

    return live && current && live.id === current.id
      ? { ...current, x: live.x, y: live.y }
      : current;
  };

  return (
    <View class="gap-4">
      <View class="flex-row items-center gap-2">
        <View class="size-6 items-center justify-center rounded-sm bg-muted">
          <Icon
            icon={kindSpec(node() ? nodeKind(node()!) : null).icon}
            size={12}
            class="text-muted-foreground"
          />
        </View>
        <View class="min-w-0 flex-1 flex-col">
          <Text class="truncate text-sm font-semibold text-foreground">
            {node()?.label ?? 'Node'}
          </Text>
          <Text class="truncate font-mono text-xs text-muted-foreground tabular-nums">
            {id()} · {node() ? nodeKind(node()!) : '-'}
          </Text>
        </View>
        <Badge label="node" tone="primary" />
      </View>

      <Section title="Content">
        <FieldRow label="Label">
          <TextInput
            value={node()?.label ?? ''}
            onChange={(value) => {
              if (!id()) return;

              flow.updateNode(id(), { label: value });
              fitNodeWidth(id());
            }}
            accessibilityLabel="Node label"
            class="flex-1"
          />
        </FieldRow>
        <FieldRow label="Note">
          <TextInput
            value={nodeNote()}
            onChange={(value) => {
              if (!id()) return;

              flow.updateNodeData(id(), { note: value });
              fitNodeWidth(id());
            }}
            accessibilityLabel="Node note"
            class="flex-1"
          />
        </FieldRow>
      </Section>

      <Section title="Box" hint="flow points">
        <FieldRow label="X / Y">
          <NumberField
            value={position()?.x ?? 0}
            onChange={(value) => {
              if (id()) flow.updateNode(id(), { x: value });
            }}
            accessibilityLabel="Node x"
          />
          <NumberField
            value={position()?.y ?? 0}
            onChange={(value) => {
              if (id()) flow.updateNode(id(), { y: value });
            }}
            accessibilityLabel="Node y"
          />
        </FieldRow>
        <FieldRow label="W / H">
          <NumberField
            value={node()?.width ?? 150}
            onChange={(value) => {
              if (id()) flow.updateNode(id(), { width: value });
            }}
            accessibilityLabel="Node width"
          />
          <NumberField
            value={node()?.height ?? 56}
            onChange={(value) => {
              if (id()) flow.updateNode(id(), { height: value });
            }}
            accessibilityLabel="Node height"
          />
        </FieldRow>
        <FieldRow label="Z">
          <NumberField
            value={node()?.zIndex ?? 0}
            onChange={(value) => {
              if (id()) flow.updateNode(id(), { zIndex: value });
            }}
            accessibilityLabel="Node z index"
          />
        </FieldRow>
      </Section>

      <Section title="Handles">
        {node() && nodeKind(node()!) === 'hub' ? null : (
          <>
            <FieldRow label="Source">
              <SelectField
                value={nodeHandlePosition(node(), 'source')}
                items={SIDE_OPTIONS}
                onChange={(value) => {
                  if (id()) setNodeHandlePosition(id(), 'source', value);
                }}
                accessibilityLabel="Source handle side"
                class="flex-1"
              />
            </FieldRow>
            <FieldRow label="Target">
              <SelectField
                value={nodeHandlePosition(node(), 'target')}
                items={SIDE_OPTIONS}
                onChange={(value) => {
                  if (id()) setNodeHandlePosition(id(), 'target', value);
                }}
                accessibilityLabel="Target handle side"
                class="flex-1"
              />
            </FieldRow>
          </>
        )}
        <FieldRow label="Hit slop">
          <NumberField
            value={((node()?.data ?? {}) as StudioNodeData).hitSlop ?? null}
            placeholder="10"
            onChange={(value) => {
              if (id()) flow.updateNodeData(id(), { hitSlop: value });
            }}
            onClear={() => {
              if (id()) flow.updateNodeData(id(), { hitSlop: null });
            }}
            accessibilityLabel="Handle hit slop"
            class="flex-1"
          />
        </FieldRow>
        <Value
          label="Edges"
          value={`${nodeById(id()) ? 'connected' : 'unknown'} · ${flow.getNodeConnections(id()).length} links`}
        />
      </Section>

      <Section title="Flags">
        <Toggle
          label="Draggable"
          checked={node()?.draggable ?? true}
          onChange={(value) => {
            if (id()) flow.updateNode(id(), { draggable: value });
          }}
        />
        <Toggle
          label="Connectable"
          checked={node()?.connectable ?? true}
          onChange={(value) => {
            if (id()) flow.updateNode(id(), { connectable: value });
          }}
        />
        <Toggle
          label="Selectable"
          checked={node()?.selectable ?? true}
          onChange={(value) => {
            if (id()) flow.updateNode(id(), { selectable: value });
          }}
        />
        <Toggle
          label="Deletable"
          checked={node()?.deletable ?? true}
          onChange={(value) => {
            if (id()) flow.updateNode(id(), { deletable: value });
          }}
        />
        <Toggle
          label="Focusable"
          checked={node()?.focusable ?? true}
          onChange={(value) => {
            if (id()) flow.updateNode(id(), { focusable: value });
          }}
        />
        <Toggle
          label="Hidden"
          checked={node()?.hidden ?? false}
          onChange={(value) => {
            if (id()) flow.updateNode(id(), { hidden: value });
          }}
        />
      </Section>

      <If when={node()?.parentId}>
        <Section title="Subflow">
          <FieldRow label="Parent">
            <Text class="flex-1 font-mono text-xs text-foreground">{node()?.parentId}</Text>
            <Button
              label="Detach"
              onPress={() => {
                if (id())
                  flow.setNodes(
                    flow
                      .getNodes()
                      .map((item) =>
                        item.id === id() ? { ...item, parentId: null, extent: null } : item,
                      ),
                  );
              }}
            />
          </FieldRow>
        </Section>
      </If>

      <Section title="Actions">
        <View class="flex-row flex-wrap gap-2">
          <Button label="Duplicate" onPress={duplicateSelected} />
          <Button label="Run from" onPress={() => startRun(id())} />
          <Button label="Center" onPress={() => flow.setCenter(node()?.x ?? 0, node()?.y ?? 0)} />
          <Button label="Delete" variant="danger" onPress={deleteSelected} />
        </View>
      </Section>
    </View>
  );
}

function EdgeInspector() {
  const edge = () => selectedEdge();
  const id = () => edge()?.id ?? '';

  return (
    <View class="gap-4">
      <View class="flex-row items-center gap-2">
        <View class="size-6 items-center justify-center rounded-sm bg-muted">
          <Icon icon={kindSpec('branch').icon} size={12} class="text-muted-foreground" />
        </View>
        <View class="min-w-0 flex-1 flex-col">
          <Text class="truncate text-sm font-semibold text-foreground">{id()}</Text>
          <Text class="truncate font-mono text-xs text-muted-foreground tabular-nums">
            {edge()?.source ?? '-'} → {edge()?.target ?? '-'}
          </Text>
        </View>
        <Badge label="edge" tone="primary" />
      </View>

      <Section title="Route">
        <FieldRow label="Kind">
          <SelectField
            value={(edge()?.kind ?? 'bezier') as EdgeRoute}
            items={EDGE_ROUTE_OPTIONS}
            onChange={(value) => {
              if (id()) flow.updateEdge(id(), { kind: value });
            }}
            accessibilityLabel="Edge route kind"
            class="flex-1"
          />
        </FieldRow>
        <FieldRow label="Type">
          <SelectField
            value={(edge()?.edgeType ?? 'default') as 'default' | 'wire'}
            items={EDGE_TYPE_OPTIONS}
            onChange={(value) => {
              if (!id()) return;

              if (value === 'wire') flow.updateEdge(id(), { edgeType: 'wire' });
              else
                flow.setEdges(
                  flow
                    .getEdges()
                    .map((item) => (item.id === id() ? { ...item, edgeType: null } : item)),
                );
            }}
            accessibilityLabel="Edge content type"
            class="flex-1"
          />
        </FieldRow>
        <FieldRow label="Label">
          <TextInput
            value={edge()?.label ?? ''}
            onChange={(value) => {
              if (id()) flow.updateEdge(id(), { label: value });
            }}
            accessibilityLabel="Edge label"
            class="flex-1"
          />
        </FieldRow>
        <Toggle
          label="Animated"
          checked={edge()?.animated ?? false}
          onChange={(value) => {
            if (id()) flow.updateEdge(id(), { animated: value });
          }}
        />
        <Toggle
          label="Label background"
          checked={edge()?.labelShowBg ?? true}
          onChange={(value) => {
            if (id()) flow.updateEdge(id(), { labelShowBg: value });
          }}
        />
        <FieldRow label="Label padding">
          <NumberField
            value={edge()?.labelBgPadding ?? null}
            placeholder="4"
            onChange={(value) => {
              if (id()) flow.updateEdge(id(), { labelBgPadding: value });
            }}
            accessibilityLabel="Label background padding"
            class="flex-1"
          />
        </FieldRow>
        <FieldRow label="Label radius">
          <NumberField
            value={edge()?.labelBgRadius ?? null}
            placeholder="2"
            onChange={(value) => {
              if (id()) flow.updateEdge(id(), { labelBgRadius: value });
            }}
            accessibilityLabel="Label background radius"
            class="flex-1"
          />
        </FieldRow>
      </Section>

      <Section title="Markers">
        <FieldRow label="Start">
          <Button
            label={edge()?.markerStart?.kind ?? 'none'}
            class="shrink-0"
            onPress={() => {
              if (id()) cycleMarker(id(), 'start');
            }}
          />
          <NumberField
            value={edge()?.markerStart?.width ?? null}
            placeholder="20"
            onChange={(value) => setMarkerDimension(id(), 'start', 'width', value)}
            onClear={() => setMarkerDimension(id(), 'start', 'width', null)}
            accessibilityLabel="Start marker width"
            class="min-w-0"
          />
          <NumberField
            value={edge()?.markerStart?.height ?? null}
            placeholder="20"
            onChange={(value) => setMarkerDimension(id(), 'start', 'height', value)}
            onClear={() => setMarkerDimension(id(), 'start', 'height', null)}
            accessibilityLabel="Start marker height"
            class="min-w-0"
          />
          <NumberField
            value={edge()?.markerStart?.strokeWidth ?? null}
            placeholder="1"
            onChange={(value) => setMarkerDimension(id(), 'start', 'strokeWidth', value)}
            onClear={() => setMarkerDimension(id(), 'start', 'strokeWidth', null)}
            accessibilityLabel="Start marker stroke width"
            class="min-w-0"
          />
        </FieldRow>
        <FieldRow label="Start color">
          <TextInput
            value={edge()?.markerStart?.color ?? ''}
            onChange={(value) => {
              if (id()) setMarkerColor(id(), 'start', value);
            }}
            placeholder="token default"
            accessibilityLabel="Start marker color"
            class="flex-1"
          />
        </FieldRow>
        <FieldRow label="End">
          <Button
            label={edge()?.markerEnd?.kind ?? 'none'}
            class="shrink-0"
            onPress={() => {
              if (id()) cycleMarker(id(), 'end');
            }}
          />
          <NumberField
            value={edge()?.markerEnd?.width ?? null}
            placeholder="20"
            onChange={(value) => setMarkerDimension(id(), 'end', 'width', value)}
            onClear={() => setMarkerDimension(id(), 'end', 'width', null)}
            accessibilityLabel="End marker width"
            class="min-w-0"
          />
          <NumberField
            value={edge()?.markerEnd?.height ?? null}
            placeholder="20"
            onChange={(value) => setMarkerDimension(id(), 'end', 'height', value)}
            onClear={() => setMarkerDimension(id(), 'end', 'height', null)}
            accessibilityLabel="End marker height"
            class="min-w-0"
          />
          <NumberField
            value={edge()?.markerEnd?.strokeWidth ?? null}
            placeholder="1"
            onChange={(value) => setMarkerDimension(id(), 'end', 'strokeWidth', value)}
            onClear={() => setMarkerDimension(id(), 'end', 'strokeWidth', null)}
            accessibilityLabel="End marker stroke width"
            class="min-w-0"
          />
        </FieldRow>
        <FieldRow label="End color">
          <TextInput
            value={edge()?.markerEnd?.color ?? ''}
            onChange={(value) => {
              if (id()) setMarkerColor(id(), 'end', value);
            }}
            placeholder="token default"
            accessibilityLabel="End marker color"
            class="flex-1"
          />
        </FieldRow>
        <Button
          label="Clear markers"
          onPress={() => {
            if (id()) clearMarkers(id());
          }}
        />
      </Section>

      <Section title="Path options" hint="kind-dependent">
        <FieldRow label="Offset">
          <NumberField
            value={edge()?.pathOptions?.offset ?? 20}
            onChange={(value) => setEdgePathOption(id(), 'offset', value)}
            accessibilityLabel="Path offset"
          />
        </FieldRow>
        <FieldRow label="Radius">
          <NumberField
            value={edge()?.pathOptions?.borderRadius ?? 5}
            onChange={(value) => setEdgePathOption(id(), 'borderRadius', value)}
            accessibilityLabel="Path corner radius"
          />
        </FieldRow>
        <FieldRow label="Curve">
          <NumberField
            value={edge()?.pathOptions?.curvature ?? 0.25}
            onChange={(value) => setEdgePathOption(id(), 'curvature', value)}
            accessibilityLabel="Path curvature"
          />
        </FieldRow>
        <FieldRow label="Step at">
          <NumberField
            value={edge()?.pathOptions?.stepPosition ?? 0.5}
            onChange={(value) => setEdgePathOption(id(), 'stepPosition', value)}
            accessibilityLabel="Smooth step position"
          />
        </FieldRow>
        <FieldRow label="Center X">
          <NumberField
            value={edge()?.pathOptions?.center?.x ?? null}
            placeholder="auto"
            onChange={(value) => setEdgeCenterAxis(id(), 'x', value)}
            accessibilityLabel="Path center x"
            class="flex-1"
          />
        </FieldRow>
        <FieldRow label="Center Y">
          <NumberField
            value={edge()?.pathOptions?.center?.y ?? null}
            placeholder="auto"
            onChange={(value) => setEdgeCenterAxis(id(), 'y', value)}
            accessibilityLabel="Path center y"
            class="flex-1"
          />
        </FieldRow>
      </Section>

      <Section title="Hit and paint">
        <FieldRow label="Hit width">
          <NumberField
            value={edge()?.interactionWidth ?? 10}
            onChange={(value) => {
              if (id()) flow.updateEdge(id(), { interactionWidth: value });
            }}
            accessibilityLabel="Edge interaction width"
          />
        </FieldRow>
        <FieldRow label="Z">
          <NumberField
            value={edge()?.zIndex ?? 0}
            onChange={(value) => {
              if (id()) flow.updateEdge(id(), { zIndex: value });
            }}
            accessibilityLabel="Edge z index"
          />
        </FieldRow>
      </Section>

      <Section title="Flags">
        <Toggle
          label="Selectable"
          checked={edge()?.selectable ?? true}
          onChange={(value) => {
            if (id()) flow.updateEdge(id(), { selectable: value });
          }}
        />
        <Toggle
          label="Reconnectable"
          checked={edge()?.reconnectable ?? true}
          onChange={(value) => {
            if (id()) flow.updateEdge(id(), { reconnectable: value });
          }}
        />
        <Toggle
          label="Deletable"
          checked={edge()?.deletable ?? true}
          onChange={(value) => {
            if (id()) flow.updateEdge(id(), { deletable: value });
          }}
        />
        <Toggle
          label="Focusable"
          checked={edge()?.focusable ?? true}
          onChange={(value) => {
            if (id()) flow.updateEdge(id(), { focusable: value });
          }}
        />
        <Toggle
          label="Hidden"
          checked={edge()?.hidden ?? false}
          onChange={(value) => {
            if (id()) flow.updateEdge(id(), { hidden: value });
          }}
        />
      </Section>

      <Section title="Actions">
        <View class="flex-row flex-wrap gap-2">
          <Button
            label="Reverse"
            onPress={() => {
              if (id()) reverseEdge(id());
            }}
          />
          <Button label="Delete" variant="danger" onPress={deleteSelected} />
        </View>
      </Section>
    </View>
  );
}

function GraphSummary() {
  return (
    <View class="gap-4">
      <View class="flex-row gap-2">
        <Metric label="Nodes" value={String(stats().nodes)} />
        <Metric label="Edges" value={String(stats().edges)} />
        <Metric label="Groups" value={String(stats().groups)} />
      </View>
      <View class="flex-row gap-2">
        <Metric label="Zoom" value={`${viewport().zoom.toFixed(2)}×`} />
        <Metric label="Selected" value={String(stats().selected)} />
      </View>

      <Divider />

      <Section title="Viewport">
        <Value
          label="Now"
          value={`${Math.round(viewport().x)}, ${Math.round(viewport().y)} · ${viewport().zoom.toFixed(2)}×`}
          mono
        />
        <Value label="Center" value={canvasCenterText()} mono />
        <View class="flex-row gap-2">
          <Button label="Fit graph" onPress={fitGraph} />
          <Button
            label="Identity"
            onPress={() => {
              noteViewportGesture();
              flow.setViewport({ x: 0, y: 0, zoom: 1 });
            }}
          />
        </View>
      </Section>

      <Section title="Snapshot" hint="controller.toSnapshot()">
        <Text class="text-xs text-muted-foreground tabular-nums">{snapshotText()}</Text>
        <View class="flex-row gap-2">
          <Button label="Capture" onPress={captureSnapshot} />
          <Button label="Restore" onPress={restoreSnapshot} />
        </View>
      </Section>

      <Section title="Controller probes" hint="read-only">
        <View class="flex-row flex-wrap gap-2">
          <Button label="Bounds" onPress={() => probeController('bounds')} />
          <Button label="Measure" onPress={() => probeController('measure')} />
          <Button label="Links" onPress={() => probeController('connections')} />
          <Button label="Viewport" onPress={() => probeController('viewport')} />
          <Button label="Geometry" onPress={() => probeController('geometry')} />
        </View>
        <View selectable>
          <Text class="font-mono text-xs text-muted-foreground tabular-nums">{probeText()}</Text>
        </View>
      </Section>

      <Section title="Selection">
        <Text class="text-xs text-muted-foreground tabular-nums">{selectionText()}</Text>
        <Empty
          title="Nothing selected"
          hint="Press a node or an edge; the inspector follows the selection."
        />
      </Section>

      <Section title="Edges" hint="select to inspect">
        <Each of={edges()} key={(edge) => edge.id}>
          {(edge) => (
            <ListItem
              onPress={() => selectEdge(edge().id)}
              accessibilityLabel={`Select edge ${edge().id}`}
              testID={`graph-edge-${edge().id}`}
            >
              <View class="min-w-0 flex-1 flex-col items-start">
                <Text class="truncate text-xs text-foreground">{edge().id}</Text>
                <Text class="truncate font-mono text-xs text-muted-foreground tabular-nums">
                  {edge().source} → {edge().target}
                </Text>
              </View>
            </ListItem>
          )}
        </Each>
        <If when={edges().length === 0}>
          <Empty title="No edges" hint="Connect two handles to add one." />
        </If>
      </Section>

      <Section title="Danger">
        <Button label="Reset graph to seed" variant="danger" onPress={resetGraph} />
      </Section>
    </View>
  );
}

function InspectPane() {
  return (
    <If
      when={selectedNode()}
      else={
        <If when={selectedEdge()} else={<GraphSummary />}>
          <EdgeInspector />
        </If>
      }
    >
      <NodeInspector />
    </If>
  );
}

function CanvasPane() {
  return (
    <View class="gap-4">
      <Section title="Interaction">
        <Toggle label="Interactive" checked={interactive()} onChange={interactive.set} />
        <Toggle label="Nodes draggable" checked={nodesDraggable()} onChange={nodesDraggable.set} />
        <Toggle
          label="Nodes connectable"
          checked={nodesConnectable()}
          onChange={nodesConnectable.set}
        />
        <Toggle
          label="Elements selectable"
          checked={elementsSelectable()}
          onChange={elementsSelectable.set}
        />
        <Toggle label="Pan on drag" checked={panOnDrag()} onChange={panOnDrag.set} />
        <Toggle label="Pan on scroll" checked={panOnScroll()} onChange={panOnScroll.set} />
        <Toggle label="Zoom on scroll" checked={zoomOnScroll()} onChange={zoomOnScroll.set} />
        <Toggle
          label="Zoom on double press"
          checked={zoomOnDoubleClick()}
          onChange={zoomOnDoubleClick.set}
        />
        <Toggle
          label="Selection on drag"
          checked={selectionOnDrag()}
          onChange={selectionOnDrag.set}
        />
        <Toggle label="Live tracking" checked={liveTracking()} onChange={liveTracking.set} />
        <Toggle
          label="Auto-pan node drag"
          checked={autoPanOnNodeDrag()}
          onChange={autoPanOnNodeDrag.set}
        />
        <Toggle
          label="Auto-pan connect"
          checked={autoPanOnConnect()}
          onChange={autoPanOnConnect.set}
        />
        <Toggle
          label="Auto-pan selection"
          checked={autoPanOnSelection()}
          onChange={autoPanOnSelection.set}
        />
        <Toggle
          label="Limit pan to extent"
          checked={translateExtentOn()}
          onChange={translateExtentOn.set}
        />
        <Toggle
          label="Node resize controls"
          checked={showResizeControls()}
          onChange={showResizeControls.set}
        />
        <FieldRow label="Pan mode">
          <Segmented
            value={panOnScrollMode()}
            options={[
              { value: 'free', label: 'Free' },
              { value: 'vertical', label: 'Vertical' },
              { value: 'horizontal', label: 'Horizontal' },
            ]}
            onChange={panOnScrollMode.set}
            accessibilityLabel="Pan on scroll mode"
            class="flex-1"
          />
        </FieldRow>
        {/* Animated-dash replay cap: 30 fps is the library default and keeps an idle canvas cheap; Uncapped replays at display rate for a perfectly smooth march, at noticeably more CPU while an animated edge is on screen (compare in Activity Monitor). */}
        <FieldRow label="Dash rate">
          <SelectField
            value={String(dashFrameRate())}
            items={[
              { value: '10', label: '10 fps' },
              { value: '30', label: '30 fps' },
              { value: '60', label: '60 fps' },
              { value: '0', label: 'Uncapped' },
            ]}
            onChange={(value) => dashFrameRate.set(Number(value))}
            accessibilityLabel="Dash frame rate"
            class="flex-1"
          />
        </FieldRow>
      </Section>

      <Section title="Layout">
        <Toggle label="Snap to grid" checked={snapEnabled()} onChange={snapEnabled.set} />
        <Toggle label="Node extent" checked={extentEnabled()} onChange={extentEnabled.set} />
        <Toggle label="Render Only Visible Elements" checked={culling()} onChange={culling.set} />
        <Toggle
          label="Elevate selected nodes"
          checked={elevateNodes()}
          onChange={elevateNodes.set}
        />
        <Toggle
          label="Elevate selected edges"
          checked={elevateEdges()}
          onChange={elevateEdges.set}
        />
        <FieldRow label="Z mode">
          <Segmented
            value={zIndexMode()}
            options={[
              { value: 'auto', label: 'Auto' },
              { value: 'basic', label: 'Basic' },
              { value: 'manual', label: 'Manual' },
            ]}
            onChange={zIndexMode.set}
            accessibilityLabel="Z index mode"
            class="flex-1"
          />
        </FieldRow>
        <FieldRow label="Select">
          <Segmented
            value={selectionMode()}
            options={[
              { value: 'partial', label: 'Overlap' },
              { value: 'full', label: 'Contain' },
            ]}
            onChange={selectionMode.set}
            accessibilityLabel="Selection mode"
            class="flex-1"
          />
        </FieldRow>
      </Section>

      <Section title="Connect">
        <FieldRow label="Mode">
          <Segmented
            value={connectionMode()}
            options={[
              { value: 'strict', label: 'Strict' },
              { value: 'loose', label: 'Loose' },
            ]}
            onChange={connectionMode.set}
            accessibilityLabel="Connection mode"
            class="flex-1"
          />
        </FieldRow>
        <FieldRow label="Line">
          <SelectField
            value={connectionLineKind()}
            items={CONNECTION_LINE_OPTIONS}
            onChange={connectionLineKind.set}
            accessibilityLabel="Connection line kind"
            class="flex-1"
          />
        </FieldRow>
        <Toggle label="Connect on click" checked={connectOnClick()} onChange={connectOnClick.set} />
        <Toggle
          label="Edges reconnectable"
          checked={edgesReconnectable()}
          onChange={edgesReconnectable.set}
        />
        <Toggle
          label="Custom preview line"
          checked={customConnectionLine()}
          onChange={customConnectionLine.set}
        />
        <Toggle label="Allow cycles" checked={allowCycles()} onChange={allowCycles.set} />
        <FieldRow label="Max links">
          <NumberField
            value={maxConnections()}
            onChange={(value) => {
              if (value !== null) maxConnections.set(value);
            }}
            accessibilityLabel="Max connections"
            class="flex-1"
          />
        </FieldRow>
        <FieldRow label="Snap radius">
          <NumberField
            value={connectionRadius()}
            onChange={(value) => {
              if (value !== null) connectionRadius.set(value);
            }}
            accessibilityLabel="Connection radius"
            class="flex-1"
          />
        </FieldRow>
        <FieldRow label="Re-link radius">
          <NumberField
            value={reconnectRadius()}
            onChange={(value) => {
              if (value !== null) reconnectRadius.set(value);
            }}
            accessibilityLabel="Reconnect radius"
            class="flex-1"
          />
        </FieldRow>
      </Section>

      <Section title="Chrome">
        <FieldRow label="Grid">
          <Segmented
            value={gridVariant()}
            options={[
              { value: 'dots', label: 'Dots' },
              { value: 'lines', label: 'Lines' },
              { value: 'cross', label: 'Cross' },
            ]}
            onChange={gridVariant.set}
            accessibilityLabel="Background variant"
            class="flex-1"
          />
        </FieldRow>
        {/* Built-in edge labels avoid overlaps only when set: Hide moves a colliding label along its route or hides it, Dodge also offsets it beside the route, and Off keeps the midpoint. The Demos tab's crowded labels action seeds a colliding set; off is the default so the common canvas pays no collision pass cost. */}
        <FieldRow label="Label collision">
          <SelectField
            value={labelCollision() ?? 'off'}
            items={[
              { value: 'off', label: 'Off' },
              { value: 'hide', label: 'Hide' },
              { value: 'dodge', label: 'Dodge' },
            ]}
            onChange={(value) =>
              labelCollision.set(value === 'off' ? null : (value as LabelCollision))
            }
            accessibilityLabel="Label collision"
            class="flex-1"
          />
        </FieldRow>
        <Toggle
          label="Minimap edges"
          checked={showMinimapEdges()}
          onChange={showMinimapEdges.set}
        />
        <Toggle
          label="Protect start node from delete"
          checked={protectStart()}
          onChange={protectStart.set}
        />
        <Toggle
          label="Verbose pointer events"
          checked={verboseEvents()}
          onChange={verboseEvents.set}
        />
        <Toggle label="Zoom buttons" checked={showZoomButtons()} onChange={showZoomButtons.set} />
        <Toggle label="Fit button" checked={showFitButton()} onChange={showFitButton.set} />
        <Toggle
          label="Lock button"
          checked={showInteractiveButton()}
          onChange={showInteractiveButton.set}
        />
        <Toggle
          label="Minimap inverse pan"
          checked={minimapInversePan()}
          onChange={minimapInversePan.set}
        />
        <FieldRow label="Map zoom step">
          <NumberField
            value={minimapZoomStep()}
            onChange={(value) => {
              if (value !== null) minimapZoomStep.set(value);
            }}
            accessibilityLabel="Minimap zoom step"
            class="flex-1"
          />
        </FieldRow>
        <FieldRow label="Status panel">
          <SelectField
            value={statusPanelPosition()}
            items={[
              { value: 'topLeft', label: 'Top left' },
              { value: 'topCenter', label: 'Top center' },
              { value: 'topRight', label: 'Top right' },
              { value: 'centerLeft', label: 'Left center' },
              { value: 'centerRight', label: 'Right center' },
              { value: 'bottomLeft', label: 'Bottom left' },
              { value: 'bottomCenter', label: 'Bottom center' },
              { value: 'bottomRight', label: 'Bottom right' },
            ]}
            onChange={statusPanelPosition.set}
            accessibilityLabel="Status panel position"
            class="flex-1"
          />
        </FieldRow>
      </Section>

      <Section title="Keyboard" hint="empty = library default">
        <FieldRow label="Delete key">
          <TextInput
            value={deleteKeyCode()}
            onChange={deleteKeyCode.set}
            placeholder="Backspace"
            accessibilityLabel="Delete key code"
            class="flex-1"
          />
        </FieldRow>
        <FieldRow label="Selection key">
          <TextInput
            value={selectionKeyCode()}
            onChange={selectionKeyCode.set}
            placeholder="Shift"
            accessibilityLabel="Selection key code"
            class="flex-1"
          />
        </FieldRow>
        <FieldRow label="Multi-select key">
          <TextInput
            value={multiSelectionKeyCode()}
            onChange={multiSelectionKeyCode.set}
            placeholder="Meta"
            accessibilityLabel="Multi-select key code"
            class="flex-1"
          />
        </FieldRow>
      </Section>

      <Section title="Read once at mount" hint="fixed for this session">
        <Value label="Zoom" value="0.2 – 2.5" />
        <Value label="Origin" value="0, 0" />
        <Value label="Gestures" value="live samples on" />
        <Value label="Delete" value="Backspace / Delete" />
      </Section>
    </View>
  );
}

function ThemePane() {
  return (
    <View class="gap-4">
      <Section title="Preset" hint="setTheme at runtime">
        <Segmented
          value={themeName()}
          options={[
            { value: 'studio', label: 'Studio' },
            { value: 'blueprint', label: 'Blueprint' },
            { value: 'ember', label: 'Ember' },
            { value: 'neutral', label: 'Neutral' },
          ]}
          onChange={chooseTheme}
          accessibilityLabel="Theme preset"
        />
      </Section>

      <Section title="Appearance" hint="overrides the system">
        <Segmented
          value={colorScheme()}
          options={[
            { value: 'light', label: 'Light' },
            { value: 'dark', label: 'Dark' },
          ]}
          onChange={(value) => setColorScheme(value)}
          accessibilityLabel="Appearance"
        />
      </Section>

      <Section title="Compact tuning" hint="Not for Neutral">
        <FieldRow label="Radius">
          <SelectField
            value={themeRadius()}
            items={RADIUS_OPTIONS}
            onChange={(value) => tuneTheme('radius', value)}
            accessibilityLabel="Corner radius"
            class="flex-1"
          />
        </FieldRow>
        <FieldRow label="Edge">
          <SelectField
            value={themeEdgeWidth()}
            items={EDGE_WIDTH_OPTIONS}
            onChange={(value) => tuneTheme('edge', value)}
            accessibilityLabel="Edge width"
            class="flex-1"
          />
        </FieldRow>
        <FieldRow label="Grid">
          <SelectField
            value={themeGridGap()}
            items={GRID_GAP_OPTIONS}
            onChange={(value) => tuneTheme('gap', value)}
            accessibilityLabel="Grid gap"
            class="flex-1"
          />
        </FieldRow>
      </Section>

      <Section title="Tokens" hint="semantic roles">
        <View class="flex-row flex-wrap gap-2">
          <Each of={SWATCHES} key={(swatch) => swatch.label}>
            {(swatch) => (
              <View class="gap-1">
                <View
                  testID={`swatch-${swatch().label}`}
                  class={`h-6 w-10 rounded-(--radius) border border-border ${swatch().class}`}
                />
                <Text class="text-xs text-muted-foreground">{swatch().label}</Text>
              </View>
            )}
          </Each>
        </View>
      </Section>

      <Text class="text-xs leading-snug text-muted-foreground">
        Flow surfaces read nshf-* tokens first and semantic roles second, so the canvas can be
        restyled without changing the app around it.
      </Text>
    </View>
  );
}

function DemoAction(props: {
  title: string;
  hint: string;
  testID: string;
  actionLabel?: string;
  onPress: () => void;
}) {
  return (
    <View class="flex-row items-center gap-2 rounded-(--radius) border border-border bg-background px-2 py-1.5">
      <View class="min-w-0 flex-1 flex-col">
        <Text class="text-xs font-medium text-foreground">{props.title}</Text>
        <Text class="text-xs text-muted-foreground">{props.hint}</Text>
      </View>
      <Button label={props.actionLabel ?? 'Try'} testID={props.testID} onPress={props.onPress} />
    </View>
  );
}

// The uncontrolled mini canvas: no controller, built-in node chrome and
// fallback handles, seeded once from props with a local viewport signal.
const DEMO_NODES: NodeRender[] = [
  {
    id: 'demo-a',
    x: 16,
    y: 20,
    width: 132,
    height: 44,
    selected: false,
    label: 'Built-in A',
    data: null,
  },
  {
    id: 'demo-b',
    x: 150,
    y: 96,
    width: 132,
    height: 44,
    selected: false,
    label: 'Built-in B',
    data: null,
  },
  {
    id: 'demo-c',
    x: 60,
    y: 168,
    width: 132,
    height: 44,
    selected: false,
    label: 'Built-in C',
    data: null,
  },
];

const DEMO_EDGES: EdgeRender[] = [
  { id: 'demo-ab', source: 'demo-a', target: 'demo-b', selected: false, data: null },
  { id: 'demo-bc', source: 'demo-b', target: 'demo-c', selected: false, data: null },
];

function DemosPane() {
  return (
    <View class="gap-4">
      <Text class="text-xs leading-snug text-muted-foreground">
        Each action sets up one capability so you can inspect it on the canvas, in the wiretap, or
        in this inspector.
      </Text>

      <View class="gap-2">
        <DemoAction
          title="All five edge routes"
          testID="demo-routes"
          hint="Spreads bezier, straight, step, smooth step and simple bezier across the graph."
          onPress={spreadEdgeRoutes}
        />
        <DemoAction
          title="One of each node kind"
          testID="demo-kinds"
          hint="Places every kind the palette offers around the canvas center."
          onPress={addAllKinds}
        />
        <DemoAction
          title="Subflow group"
          testID="demo-subflow"
          hint="Adds a resizable group with one child inside its extent."
          onPress={seedSubflow}
        />
        <DemoAction
          title="Group the selection"
          testID="demo-group"
          hint="Wraps selected top-level nodes in a group; select a few first."
          onPress={groupSelected}
        />
        <DemoAction
          title="Inspect an edge"
          testID="demo-inspect-edge"
          hint="Selects a seeded edge with a marker and a label."
          onPress={() => {
            flow.updateEdge('notify-merge', { selected: true });
            inspectorTab.set('inspect');
          }}
        />
        <DemoAction
          title="Inspect a group"
          testID="demo-inspect-group"
          hint="Selects the seeded subflow group and shows its resizer."
          onPress={() => {
            flow.updateNode('group-1', { selected: true });
            inspectorTab.set('inspect');
          }}
        />
        <DemoAction
          title="Wire edge tag"
          testID="demo-wire-edge"
          hint="Adds an edge whose content comes from NshFlowEdgeType."
          onPress={addWireEdge}
        />
        <DemoAction
          title="Crowded labels"
          testID="demo-crowded-labels"
          hint="Adds a clear row of four labelled edges below the graph and turns on Hide collision so the Canvas tab can compare Off, Hide and Dodge."
          onPress={addCrowdedLabels}
        />
        <DemoAction
          title="Run from start"
          testID="demo-run"
          hint="Marks nodes in order and marches their outgoing edges."
          actionLabel="Run"
          onPress={() => startRun('start')}
        />
        <DemoAction
          title="Step once"
          testID="demo-step"
          hint="Advances one node without a timer."
          actionLabel="Step"
          onPress={() => stepRun('start')}
        />
        <DemoAction
          title="Stop the run"
          testID="demo-stop"
          hint="Clears the marks and restores the edges."
          actionLabel="Stop"
          onPress={() => stopRun()}
        />
        <DemoAction
          title="Blueprint theme"
          testID="demo-theme"
          hint="Switches the whole app to the cool preset."
          actionLabel="Apply"
          onPress={() => chooseTheme('blueprint')}
        />
        <DemoAction
          title="Wiretap"
          testID="demo-clear-events"
          hint="Clears the event log so the next interaction is easy to read."
          actionLabel="Clear"
          onPress={clearEvents}
        />
        <DemoAction
          title="Snapshot"
          testID="demo-snapshot"
          hint="Captures the graph and viewport for a later restore."
          actionLabel="Capture"
          onPress={captureSnapshot}
        />
        <DemoAction
          title="Unused kinds"
          testID="demo-add-branch"
          hint={`Palette holds ${NODE_KINDS.length} kinds; every one has a renderer registered.`}
          actionLabel="Add"
          onPress={() => addNode('branch')}
        />
      </View>

      <Divider />

      <Section title="Uncontrolled canvas" hint="built-in chrome, no controller">
        <View class="flex-row gap-2">
          <Button
            label="Pan"
            size="sm"
            onPress={() =>
              demoViewport.update((current) => ({
                x: current.x + 40,
                y: current.y + 20,
                zoom: current.zoom,
              }))
            }
          />
          <Button
            label="Zoom"
            size="sm"
            onPress={() =>
              demoViewport.update((current) => ({
                ...current,
                zoom: current.zoom === 1 ? 1.2 : 1,
              }))
            }
          />
          <Button
            label="Reset"
            size="sm"
            onPress={() => demoViewport.set({ x: 0, y: 0, zoom: 1 })}
          />
        </View>
        <View class="h-60 flex-col overflow-hidden rounded-(--radius) border border-border bg-background">
          <NshFlowView
            defaultNodes={DEMO_NODES}
            defaultEdges={DEMO_EDGES}
            viewport={demoViewport()}
            onViewportChange={(event) => demoViewport.set(event.viewport)}
            fitView
            class="flex-1 min-h-0"
          />
        </View>
      </Section>

      <View class="flex-row items-center gap-2">
        <Badge
          label={`run ${runStatus()}`}
          tone={runStatus() === 'running' ? 'primary' : 'neutral'}
        />
        <Badge label={`step ${runStep()}`} />
        <Chip label="wiretap" selected={false} />
      </View>
    </View>
  );
}

export function Inspector() {
  return (
    <View
      style={{ width: INSPECTOR_WIDTH }}
      class="shrink-0 flex-col border-l border-border bg-card"
    >
      <View class="gap-2 border-b border-border px-3 py-2">
        <View class="flex-row items-center gap-2">
          <Text class="text-sm font-semibold text-foreground">Inspector</Text>
          <View class="flex-1" />
          <Badge label={selectionText()} />
        </View>
        <TabBar
          value={inspectorTab()}
          options={TABS}
          onChange={inspectorTab.set}
          accessibilityLabel="Inspector sections"
        />
      </View>

      <Scroll class="flex-1" contentClass="p-3">
        {inspectorTab() === 'inspect' ? (
          <InspectPane />
        ) : inspectorTab() === 'canvas' ? (
          <CanvasPane />
        ) : inspectorTab() === 'theme' ? (
          <ThemePane />
        ) : (
          <DemosPane />
        )}
      </Scroll>
    </View>
  );
}
