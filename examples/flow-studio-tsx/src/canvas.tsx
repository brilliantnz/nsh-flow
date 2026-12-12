// The canvas: one NshFlowView with every overlay the library ships, the
// node/edge registries, and the full event wiretap.
import { Text, View } from 'nsh';
import {
  NshFlowAttribution,
  NshFlowBackground,
  NshFlowControlButton,
  NshFlowControls,
  NshFlowEdgeLabelRenderer,
  NshFlowEdgeToolbar,
  NshFlowEdgeType,
  NshFlowMiniMap,
  NshFlowNodeResizeControl,
  NshFlowNodeResizer,
  NshFlowNodeToolbar,
  NshFlowNodeType,
  NshFlowPanel,
  NshFlowView,
  type ConnectionLineRender,
  type EdgeRender,
} from 'nsh-flow';
import { ArrowRightLeft, Copy, Grid3x3, Play, Route, Trash2 } from 'nsh-icon-lucide';
import { nodeKind } from './catalog';
import { recordEvent } from './events';
import { NodeCard } from './node-views';
import { runOrder, runStatus, runStep, startRun } from './run';
import {
  autoPanOnConnect,
  allowCycles,
  autoPanOnNodeDrag,
  autoPanOnSelection,
  connectionLineKind,
  connectionRadius,
  customConnectionLine,
  connectionMode,
  connectOnClick,
  connectEdge,
  culling,
  dashFrameRate,
  decideDelete,
  deleteSelected,
  deleteKeyCode,
  duplicateSelected,
  edgesReconnectable,
  elevateEdges,
  elevateNodes,
  elementsSelectable,
  extentEnabled,
  finishConnect,
  fitGraph,
  FIT_PADDING,
  flow,
  formatViewport,
  gridVariant,
  interactive,
  liveDrag,
  liveTracking,
  loadSeed,
  maxConnections,
  minimapInversePan,
  minimapZoomStep,
  multiSelectionKeyCode,
  nodeById,
  NODE_EXTENT,
  nodesConnectable,
  nodesDraggable,
  noteConnectStart,
  noteNodeDrag,
  panOnDrag,
  panOnScroll,
  panOnScrollMode,
  reconnectEdge,
  reconnectRadius,
  recordLiveGesture,
  recordVerbose,
  reverseEdge,
  selectedEdge,
  selectedGroupId,
  selectionMode,
  selectionOnDrag,
  selectionKeyCode,
  noteViewportGesture,
  selectedNode,
  setCanvasSize,
  showMinimapEdges,
  showFitButton,
  showInteractiveButton,
  showResizeControls,
  showZoomButtons,
  statusPanelPosition,
  snapEnabled,
  stats,
  translateExtentOn,
  viewport,
  zIndexMode,
  zoomOnDoubleClick,
  zoomOnScroll,
} from './state';
import { Badge, Icon, IconButton } from './ui';

// The custom edge type's content, placed at the edge's label point.
function EdgeTag(props: { edge: EdgeRender }) {
  return (
    <View class="flex-row items-center gap-1 rounded-(--radius) border border-border bg-popover px-1.5 py-0.5 shadow-sm">
      <Icon icon={Route} size={10} class="text-muted-foreground" />
      <Text class="text-xs text-popover-foreground">
        {props.edge.label ?? props.edge.kind ?? 'wire'}
      </Text>
    </View>
  );
}

// A flow-space badge beside the selected edge's source node, drawn through
// EdgeLabelRenderer.
function EdgeAnnotation() {
  const edge = () => selectedEdge();
  const source = () => {
    const current = edge();

    return current ? nodeById(current.source) : null;
  };
  const left = () => {
    const node = source();

    return node ? node.x + (node.width ?? 150) + 8 : 0;
  };
  const top = () => {
    const node = source();

    return node ? node.y + (node.height ?? 56) / 2 - 8 : 0;
  };

  return (
    <View style={{ position: 'absolute', left: left(), top: top() }}>
      <View class="flex-row items-center gap-1 rounded-(--radius) border border-primary/30 bg-primary/10 px-1.5 py-0.5">
        <Text class="text-xs text-primary">{edge()?.id}</Text>
      </View>
    </View>
  );
}

function CanvasStatus() {
  // Bare row: the library panel paints the surface around it.
  return (
    <View class="flex-row items-center gap-2">
      <Text class="text-xs text-foreground tabular-nums">
        {stats().nodes} n · {stats().edges} e
      </Text>
      <View class="h-3 w-px bg-border" />
      <Text class="text-xs text-muted-foreground tabular-nums">{formatViewport(viewport())}</Text>
      <If when={runStatus() !== 'idle'}>
        <Badge label={`run ${runStep()}/${runOrder().length}`} tone="primary" />
      </If>
    </View>
  );
}

function NodeQuickActions() {
  // Bare row: the library toolbar surface already paints the popover
  // card, border, radius and padding around its children.
  return (
    <View class="flex-row items-center gap-1">
      <IconButton icon={Copy} label="Duplicate node" onPress={duplicateSelected} tooltip={false} />
      <IconButton
        icon={Play}
        label="Run from node"
        onPress={() => {
          const id = selectedNode()?.id;

          if (id) startRun(id);
        }}
        tooltip={false}
      />
      <IconButton
        icon={Trash2}
        label="Delete node"
        variant="danger"
        onPress={deleteSelected}
        tooltip={false}
      />
    </View>
  );
}

function EdgeQuickActions() {
  return (
    <View class="flex-row items-center gap-1">
      <IconButton
        icon={ArrowRightLeft}
        label="Reverse edge"
        onPress={() => {
          const id = selectedEdge()?.id;

          if (id) reverseEdge(id);
        }}
        tooltip={false}
      />
      <IconButton
        icon={Route}
        label="Cycle route"
        onPress={() => {
          const edge = selectedEdge();

          if (!edge) return;

          const order = ['bezier', 'straight', 'step', 'smoothStep', 'simpleBezier'] as const;
          const at = order.indexOf((edge.kind ?? 'bezier') as (typeof order)[number]);

          flow.updateEdge(edge.id, { kind: order[(at + 1) % order.length] });
        }}
        tooltip={false}
      />
      <IconButton
        icon={Trash2}
        label="Delete edge"
        variant="danger"
        onPress={deleteSelected}
        tooltip={false}
      />
    </View>
  );
}

// A custom connection-preview renderer for the demo toggle: a dotted
// trail from the source anchor to the live pointer, straight regardless
// of the configured line kind, with a ring at the pointer end whose ink
// follows whether a drop there would connect.
function CustomPreviewLine(render: ConnectionLineRender) {
  const dots = Array.from({ length: 25 }, (_, index) => {
    const t = index / 24;

    return {
      x: render.from.x + (render.to.x - render.from.x) * t,
      y: render.from.y + (render.to.y - render.from.y) * t,
    };
  });
  const ink = render.valid ? 'bg-primary' : 'bg-muted-foreground';

  return (
    <>
      {dots.map((point) => (
        <View
          style={{ position: 'absolute', left: point.x - 3, top: point.y - 3 }}
          class={`size-1.5 rounded-full ${ink}`}
        />
      ))}
      <View
        style={{ position: 'absolute', left: render.to.x - 6, top: render.to.y - 6 }}
        class={`size-3 rounded-full border-2 ${render.valid ? 'border-primary bg-primary/30' : 'border-muted-foreground'}`}
      />
    </>
  );
}

export function Canvas() {
  return (
    <View
      testID="flow-canvas"
      class="min-h-0 min-w-80 flex-1 flex-col overflow-hidden bg-background"
      onLayout={(event) => setCanvasSize(event.bounds.size.width, event.bounds.size.height)}
    >
      <NshFlowView
        controller={flow}
        class="flex-1 min-h-0"
        fitView
        fitViewOptions={{ padding: FIT_PADDING, minZoom: 0.2, maxZoom: 1.4 }}
        liveGestures
        renderNode={(node) => <NodeCard node={node} />}
        snapToGrid={snapEnabled()}
        snapGrid={{ x: 16, y: 16 }}
        nodeExtent={extentEnabled() ? NODE_EXTENT : undefined}
        onlyRenderVisibleElements={culling()}
        interactive={interactive()}
        nodesDraggable={nodesDraggable()}
        nodesConnectable={nodesConnectable()}
        elementsSelectable={elementsSelectable()}
        panOnDrag={panOnDrag()}
        selectionMode={selectionMode()}
        selectionOnDrag={selectionOnDrag()}
        panOnScroll={panOnScroll()}
        zoomOnScroll={zoomOnScroll()}
        zoomOnDoubleClick={zoomOnDoubleClick()}
        zIndexMode={zIndexMode()}
        elevateNodesOnSelect={elevateNodes()}
        elevateEdgesOnSelect={elevateEdges()}
        animatedDashFrameRate={dashFrameRate()}
        connectionRule={{
          mode: connectionMode(),
          maxConnections: maxConnections(),
          allowCycles: allowCycles(),
        }}
        connectionRadius={connectionRadius()}
        reconnectRadius={reconnectRadius()}
        panOnScrollMode={panOnScrollMode()}
        translateExtent={translateExtentOn() ? NODE_EXTENT : undefined}
        deleteKeyCode={deleteKeyCode() || undefined}
        selectionKeyCode={selectionKeyCode() || undefined}
        multiSelectionKeyCode={multiSelectionKeyCode() || undefined}
        connectOnClick={connectOnClick()}
        edgesReconnectable={edgesReconnectable()}
        liveTracking={liveTracking()}
        autoPanOnNodeDrag={autoPanOnNodeDrag()}
        autoPanOnConnect={autoPanOnConnect()}
        autoPanOnSelection={autoPanOnSelection()}
        connectionLineKind={connectionLineKind()}
        connectionLineStyle={{ dashed: true }}
        connectionLineComponent={customConnectionLine() ? CustomPreviewLine : undefined}
        defaultEdgeOptions={{ markerEnd: { kind: 'arrowClosed' } }}
        ariaLabelConfig={{
          flow: 'Flow Studio canvas',
          nodeToolbar: 'Node actions',
          edgeToolbar: 'Edge actions',
        }}
        attribution={false}
        beforeDelete={decideDelete}
        onViewportChange={(event) => {
          viewport.set(event.viewport);
          recordEvent('viewport', 'viewport', formatViewport(event.viewport));
        }}
        onMoveStart={(event) => {
          noteViewportGesture();
          recordVerbose('viewport', 'move start', formatViewport(event.viewport));
        }}
        onMove={(event) => {
          // A drag reports its live position per frame; the inspector follows
          // the move instead of waiting for the commit.
          viewport.set(event.viewport);
          recordVerbose('viewport', 'move', formatViewport(event.viewport));
        }}
        onMoveEnd={(event) => recordEvent('viewport', 'move end', formatViewport(event.viewport))}
        onPanePress={(event) =>
          recordEvent(
            'viewport',
            'pane press',
            `${Math.round(event.position.x)},${Math.round(event.position.y)}`,
          )
        }
        onPaneContextMenu={(event) =>
          recordEvent(
            'viewport',
            'pane menu',
            `${Math.round(event.position.x)},${Math.round(event.position.y)}`,
          )
        }
        onPaneScroll={(event) =>
          recordVerbose('viewport', 'pane scroll', String(Math.round(event.delta.y)))
        }
        onPaneMouseEnter={(event) =>
          recordVerbose(
            'viewport',
            'pane enter',
            `${Math.round(event.position.x)},${Math.round(event.position.y)}`,
          )
        }
        onPaneMouseLeave={(event) =>
          recordVerbose(
            'viewport',
            'pane leave',
            `${Math.round(event.position.x)},${Math.round(event.position.y)}`,
          )
        }
        onPaneMouseMove={(event) =>
          recordVerbose(
            'viewport',
            'pane move',
            `${Math.round(event.position.x)},${Math.round(event.position.y)}`,
          )
        }
        onLiveGesture={(event) =>
          recordLiveGesture(
            `${Math.round(event.point.x)},${Math.round(event.point.y)} Δ${Math.round(event.delta.x)},${Math.round(event.delta.y)}`,
          )
        }
        onNodeClick={(event) => recordEvent('node', 'click', event.node.id)}
        onNodeDoubleClick={(event) => recordEvent('node', 'double click', event.node.id)}
        onNodeContextMenu={(event) =>
          recordEvent(
            'node',
            'context menu',
            `${event.node.id} @ ${Math.round(event.position.x)},${Math.round(event.position.y)}`,
          )
        }
        onNodeMouseEnter={(event) => recordVerbose('node', 'mouse enter', event.node.id)}
        onNodeMouseLeave={(event) => recordVerbose('node', 'mouse leave', event.node.id)}
        onNodeMouseMove={(event) => recordVerbose('node', 'mouse move', event.node.id)}
        onEdgeClick={(event) => recordEvent('edge', 'click', event.edge.id)}
        onEdgeDoubleClick={(event) => recordEvent('edge', 'double click', event.edge.id)}
        onEdgeContextMenu={(event) =>
          recordEvent(
            'edge',
            'context menu',
            `${event.edge.id} @ ${Math.round(event.position.x)},${Math.round(event.position.y)}`,
          )
        }
        onEdgeMouseEnter={(event) => recordVerbose('edge', 'mouse enter', event.edge.id)}
        onEdgeMouseLeave={(event) => recordVerbose('edge', 'mouse leave', event.edge.id)}
        onEdgeMouseMove={(event) => recordVerbose('edge', 'mouse move', event.edge.id)}
        onSelectionStart={() => recordEvent('selection', 'box start')}
        onSelectionEnd={() => recordEvent('selection', 'box end')}
        onSelectionDragStart={(event) =>
          recordEvent('selection', 'drag start', String(event.nodes.length))
        }
        onSelectionDrag={(event) => recordVerbose('selection', 'drag', String(event.nodes.length))}
        onSelectionDragStop={(event) =>
          recordEvent('selection', 'drag stop', String(event.nodes.length))
        }
        onSelectionContextMenu={(event) =>
          recordEvent('selection', 'context menu', `${event.nodes.length} nodes`)
        }
        onNodeDragStart={(event) => recordEvent('node', 'drag start', event.node.id)}
        onNodeDrag={(event) => noteNodeDrag(event)}
        onNodeDragStop={(event) => {
          liveDrag.set(null);
          recordEvent('node', 'drag stop', event.node.id);
        }}
        onNodeResizeStart={(event) =>
          recordEvent(
            'resize',
            'start',
            `${event.node.id} ${Math.round(event.params.width)}×${Math.round(event.params.height)}`,
          )
        }
        onNodeResize={(event) =>
          recordEvent(
            'resize',
            'commit',
            `${event.node.id} ${Math.round(event.params.width)}×${Math.round(event.params.height)}`,
          )
        }
        onNodeResizeEnd={(event) =>
          recordEvent(
            'resize',
            'end',
            `${event.node.id} ${Math.round(event.params.width)}×${Math.round(event.params.height)}`,
          )
        }
        onConnectStart={noteConnectStart}
        onConnect={(event) => connectEdge(event.connection)}
        onConnectEnd={finishConnect}
        onReconnect={reconnectEdge}
        onReconnectStart={(event) =>
          recordEvent('connect', 'reconnect start', `${event.edge.id} ${event.side}`)
        }
        onReconnectEnd={(event) => recordEvent('connect', 'reconnect end', event.edge.id)}
        onClickConnectStart={(event) =>
          recordEvent('connect', 'click start', `${event.node}:${event.handle ?? '-'}`)
        }
        onClickConnectEnd={(event) =>
          recordEvent(
            'connect',
            'click end',
            event.connection ? `${event.connection.source} → ${event.connection.target}` : 'none',
          )
        }
        onInit={(event) => {
          recordEvent('system', 'init', formatViewport(event.viewport));
          // The document loads once the canvas and its kind registries are
          // mounted; the controller's fit then frames the whole graph. The
          // window frame can still be restored after this layout, so the
          // startup window refits when the canvas settles at its real size.
          loadSeed();
          fitGraph();
        }}
        onNodesChange={(changes) => recordEvent('node', 'changes', String(changes.length))}
        onEdgesChange={(changes) => recordEvent('edge', 'changes', String(changes.length))}
        onSelectionChange={(event) =>
          recordEvent(
            'selection',
            'selection change',
            `${event.nodes.length} nodes · ${event.edges.length} edges`,
          )
        }
        onNodesDelete={(event) =>
          recordEvent('delete', 'nodes', event.nodes.map((node) => node.id).join(','))
        }
        onEdgesDelete={(event) =>
          recordEvent('delete', 'edges', event.edges.map((edge) => edge.id).join(','))
        }
        onDelete={(event) =>
          recordEvent(
            'delete',
            'delete',
            `${event.nodes.length} nodes · ${event.edges.length} edges`,
          )
        }
        onError={(error) => recordEvent('system', 'error', `${error.id} ${error.message}`)}
      >
        <NshFlowNodeType kind="badge" render={(node) => <NodeCard node={node} />} />

        <NshFlowEdgeType kind="wire" render={(edge) => <EdgeTag edge={edge} />} />

        <NshFlowBackground variant={gridVariant()} />

        <NshFlowControls
          position="topRight"
          orientation="vertical"
          showZoom={showZoomButtons()}
          showFitView={showFitButton()}
          showInteractive={showInteractiveButton()}
          onZoomIn={() => {
            noteViewportGesture();
            recordEvent('viewport', 'controls', 'zoom in');
          }}
          onZoomOut={() => {
            noteViewportGesture();
            recordEvent('viewport', 'controls', 'zoom out');
          }}
          onFitView={() => {
            noteViewportGesture();
            recordEvent('viewport', 'controls', 'fit');
          }}
          onInteractiveChange={(value) =>
            recordEvent('viewport', 'controls', `interactive ${value}`)
          }
        >
          <NshFlowControlButton
            label="Cycle grid"
            onPress={() =>
              gridVariant.update((current) =>
                current === 'dots' ? 'lines' : current === 'lines' ? 'cross' : 'dots',
              )
            }
          >
            <Icon icon={Grid3x3} size={13} class="text-foreground" />
          </NshFlowControlButton>
        </NshFlowControls>

        <NshFlowMiniMap
          position="bottomRight"
          width={148}
          height={92}
          padding={20}
          pannable
          zoomable
          showEdges={showMinimapEdges()}
          zoomStep={minimapZoomStep()}
          inversePan={minimapInversePan()}
          offsetScale={6}
          ariaLabel="Flow minimap"
          onNodePress={(node) =>
            flow.setCenter(node.x + (node.width ?? 150) / 2, node.y + (node.height ?? 56) / 2)
          }
        />

        <NshFlowAttribution position="bottomLeft" label="Flow Studio · nsh-flow" />

        <NshFlowPanel position={statusPanelPosition()} label="Canvas status">
          <CanvasStatus />
        </NshFlowPanel>

        <NshFlowPanel position="bottomCenter">
          <Text class="text-xs text-muted-foreground">
            Shift-drag select · Space pan · ⌫ delete · drop a connection on empty canvas to add a
            node
          </Text>
        </NshFlowPanel>

        <NshFlowNodeToolbar position="top" offset={6}>
          <NodeQuickActions />
        </NshFlowNodeToolbar>

        <NshFlowEdgeToolbar position="top" offset={6}>
          <EdgeQuickActions />
        </NshFlowEdgeToolbar>

        <If when={selectedGroupId()}>
          {(id) => (
            <NshFlowNodeResizer
              nodeId={id()}
              minWidth={160}
              minHeight={96}
              onResizeStart={(event) =>
                recordEvent(
                  'resize',
                  'resizer start',
                  `${event.node.id} ${Math.round(event.params.width)}×${Math.round(event.params.height)}`,
                )
              }
              onResize={(event) =>
                recordEvent(
                  'resize',
                  'resizer commit',
                  `${event.node.id} ${Math.round(event.params.width)}×${Math.round(event.params.height)}`,
                )
              }
              onResizeEnd={(event) =>
                recordEvent(
                  'resize',
                  'resizer end',
                  `${event.node.id} ${Math.round(event.params.width)}×${Math.round(event.params.height)}`,
                )
              }
            />
          )}
        </If>

        <If
          when={
            showResizeControls() && selectedNode() && nodeKind(selectedNode()!) !== 'group'
              ? selectedNode()!.id
              : null
          }
        >
          {(id) => <NshFlowNodeResizeControl nodeId={id()} minWidth={160} minHeight={96} />}
        </If>

        <NshFlowEdgeLabelRenderer label="Edge annotations" class="pointer-events-none">
          <If when={selectedEdge()}>
            <EdgeAnnotation />
          </If>
        </NshFlowEdgeLabelRenderer>
      </NshFlowView>
    </View>
  );
}
