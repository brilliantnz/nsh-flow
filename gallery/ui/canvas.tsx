import { Text, View, token } from 'nsh';
import {
  Geometry,
  NshFlowAttribution,
  NshFlowBackground,
  NshFlowControlButton,
  NshFlowControls,
  NshFlowEdgeLabelRenderer,
  NshFlowEdgeText,
  NshFlowEdgeToolbar,
  NshFlowEdgeType,
  NshFlowMiniMap,
  NshFlowNodeResizeControl,
  NshFlowNodeToolbar,
  NshFlowNodeType,
  NshFlowPanel,
  NshFlowView,
  NshFlowViewportPortal,
  type ConnectionLineRender,
} from 'nsh-flow';
import { route } from '../router';
import {
  CONNECTION_RULE,
  EDGE_TOOLBAR_EDGE,
  EXTENT,
  GRID,
  NODE_TOOLBAR_GROUP,
  NODE_TOOLBAR_NODE,
  OPTION_CONNECTION_RADIUS,
  OPTION_LINE_CONTAINER_CLASS,
  OPTION_RECONNECT_RADIUS,
  UNCONTROLLED_EDGES,
  UNCONTROLLED_NODES,
  VIEW_TRANSLATE_EXTENT,
  animateViewport,
  autoPanOnConnect,
  autoPanOnNodeDrag,
  autoPanOnNodeFocus,
  autoPanOnSelection,
  autoPanSpeed,
  connectionLineKind,
  connectionMode,
  controlReject,
  controlVisible,
  deleteKey,
  disableKeyboardA11y,
  edgeInteractionWidth,
  edgeToolbarAlign,
  edgeToolbarPosition,
  edgesFocusable,
  edgesReconnectable,
  elementsSelectable,
  elevateEdgesOnSelect,
  elevateNodesOnSelect,
  flow,
  formatConnection,
  formatToolbar,
  formatViewport,
  grid,
  lastConnection,
  lastDelete,
  lastEnd,
  lastResize,
  lastStart,
  liveTracking,
  minimapEdges,
  minimapInverse,
  multiSelectionKey,
  nodeToolbarAlign,
  nodeToolbarPosition,
  nodesConnectable,
  nodesDraggable,
  nodesFocusable,
  onlyRenderVisible,
  panActivationKey,
  panOnDrag,
  panOnScroll,
  panOnScrollMode,
  panOnScrollSpeed,
  recordControlCommit,
  recordCustomPress,
  recordControlFit,
  recordControlInteractive,
  recordControlZoom,
  recordControlEnd,
  recordControlStart,
  recordMinimapPress,
  recordEvent,
  selectNodesOnDrag,
  selectionKey,
  selectionMode,
  translateExtentEnabled,
  uncontrolledViewport,
  viewInteractive,
  viewMaxZoom,
  viewMinZoom,
  zoomActivationKey,
  zoomOnDoubleClick,
  zoomOnPinch,
  zoomOnScroll,
  zIndexMode,
} from '../state';
import { renderVariantNode } from '../ui';

// The in-progress line's custom renderer on the Edge options page: a dot at
// the pointer that turns destructive when a drop there would not connect.
function customConnectionLine(line: ConnectionLineRender) {
  return (
    <View style={{ position: 'absolute', left: line.to.x - 5, top: line.to.y - 5 }}>
      <View
        class={
          line.valid
            ? 'h-2.5 w-2.5 rounded-full border border-primary bg-primary'
            : 'h-2.5 w-2.5 rounded-full border border-destructive bg-destructive'
        }
      />
    </View>
  );
}

// Every panel position, both toolbars, the horizontal controls, the minimap
// variants, the styled edge texts and both flow-space portals.
function panelOverlays() {
  return (
    <>
      <NshFlowBackground offset={{ x: 12, y: 8 }} color="#cbd5e1" bgColor="#f8fafc" />
      <NshFlowPanel position="topLeft">
        <Text class="text-popover-foreground text-xs">Panel topLeft</Text>
      </NshFlowPanel>
      <NshFlowPanel position="topCenter">
        <Text class="text-popover-foreground text-xs">Panel topCenter</Text>
      </NshFlowPanel>
      <NshFlowPanel position="topRight">
        <Text class="text-popover-foreground text-xs">Panel topRight</Text>
      </NshFlowPanel>
      <NshFlowPanel position="centerLeft">
        <Text class="text-popover-foreground text-xs">Panel centerLeft</Text>
      </NshFlowPanel>
      <NshFlowPanel position="centerRight">
        <Text class="text-popover-foreground text-xs">Panel centerRight</Text>
      </NshFlowPanel>
      <NshFlowPanel position="bottomLeft">
        <Text class="text-popover-foreground text-xs">Panel bottomLeft</Text>
      </NshFlowPanel>
      <NshFlowPanel position="bottomCenter">
        <Text class="text-popover-foreground text-xs">Panel bottomCenter</Text>
      </NshFlowPanel>
      <NshFlowPanel position="bottomRight">
        <Text class="text-popover-foreground text-xs">Panel bottomRight</Text>
      </NshFlowPanel>
      <NshFlowMiniMap
        position="bottomCenter"
        width={160}
        height={100}
        padding={16}
        pannable
        zoomable
        ariaLabel="Gallery minimap"
        nodeColor="#0ea5e9"
        nodeStrokeColor="#1e3a8a"
        nodeStrokeWidth={1}
        bgColor="#f8fafc"
        maskColor="#e2e8f0"
        maskStrokeColor="#0284c7"
        maskStrokeWidth={2}
        zoomStep={1.4}
      />
      <NshFlowAttribution label="Custom attribution" />
      <NshFlowNodeToolbar
        node={NODE_TOOLBAR_NODE}
        position={nodeToolbarPosition()}
        align={nodeToolbarAlign()}
      >
        <Text class="text-popover-foreground text-xs">
          {formatToolbar('node', nodeToolbarPosition(), nodeToolbarAlign())}
        </Text>
      </NshFlowNodeToolbar>
      <NshFlowNodeToolbar nodes={NODE_TOOLBAR_GROUP} position="bottom">
        <Text class="text-popover-foreground text-xs">Group toolbar a,b</Text>
      </NshFlowNodeToolbar>
      <NshFlowEdgeToolbar
        edge={EDGE_TOOLBAR_EDGE}
        position={edgeToolbarPosition()}
        align={edgeToolbarAlign()}
      >
        <Text class="text-popover-foreground text-xs">
          {formatToolbar('edge', edgeToolbarPosition(), edgeToolbarAlign())}
        </Text>
      </NshFlowEdgeToolbar>
      <NshFlowControls
        position="topRight"
        orientation="horizontal"
        showZoom
        showFitView
        showInteractive
        onZoomIn={recordControlZoom}
        onZoomOut={recordControlZoom}
        onFitView={recordControlFit}
        onInteractiveChange={(interactive) => recordControlInteractive(String(interactive))}
      >
        <NshFlowControlButton label="Custom" onPress={recordCustomPress}>
          <Text class="text-foreground text-xs">+</Text>
        </NshFlowControlButton>
      </NshFlowControls>
      <NshFlowEdgeText x={340} y={280} label="Bare edge text" showBg={false} />
      <NshFlowEdgeText x={340} y={310} label="Boxed edge text" bgPadding={6} bgRadius={4} />
      <NshFlowEdgeLabelRenderer label="Edge annotations">
        <View style={{ position: 'absolute', left: 430, top: 250 }}>
          <Text class="text-muted-foreground text-xs">Edge label</Text>
        </View>
      </NshFlowEdgeLabelRenderer>
      <NshFlowViewportPortal label="Viewport annotations">
        <View style={{ position: 'absolute', left: 600, top: 260 }}>
          <Text class="text-muted-foreground text-xs">Portal badge</Text>
        </View>
      </NshFlowViewportPortal>
    </>
  );
}

// One single-control registration per position: corner handles on b and side
// lines on d, with the limits, direction, guard, colour and handlers the page
// reports.
function resizeControlOverlays() {
  return (
    <>
      <NshFlowNodeResizeControl
        nodeId="b"
        position="topLeft"
        variant="handle"
        minWidth={80}
        minHeight={40}
        autoScale={false}
        color={token('primary')}
        onResizeStart={recordControlStart}
        onResize={recordControlCommit}
        onResizeEnd={recordControlEnd}
      />
      <NshFlowNodeResizeControl
        nodeId="b"
        position="topRight"
        variant="handle"
        resizeDirection="horizontal"
      />
      <NshFlowNodeResizeControl
        nodeId="b"
        position="bottomLeft"
        variant="handle"
        maxWidth={200}
        maxHeight={100}
      />
      <NshFlowNodeResizeControl
        nodeId="b"
        position="bottomRight"
        variant="handle"
        minWidth={120}
        maxWidth={200}
        minHeight={40}
        maxHeight={100}
        resizeDirection="horizontal"
        shouldResize={() => !controlReject()}
        onResizeStart={recordControlStart}
        onResize={recordControlCommit}
        onResizeEnd={recordControlEnd}
      />
      <NshFlowNodeResizeControl
        nodeId="d"
        position="top"
        variant="line"
        resizeDirection="vertical"
      />
      <NshFlowNodeResizeControl
        nodeId="d"
        position="right"
        variant="line"
        maxWidth={220}
        resizeDirection="horizontal"
        color={token('primary')}
        onResizeStart={recordControlStart}
        onResize={recordControlCommit}
        onResizeEnd={recordControlEnd}
      />
      <NshFlowNodeResizeControl
        nodeId="d"
        position="bottom"
        variant="line"
        isVisible={controlVisible()}
      />
      <NshFlowNodeResizeControl nodeId="d" position="left" variant="line" maxHeight={140} />
    </>
  );
}

// The custom node and edge renderers the Registries page registers with the
// enclosing canvas.
function registryOverlays() {
  return (
    <>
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
        render={(edge) => <Text class="text-muted-foreground text-xs">Gallery edge {edge.id}</Text>}
      />
    </>
  );
}

// One canvas for the whole app. The shell mounts it once beside the active
// page, so switching pages only swaps the page and the canvas's route-bound
// props and overlay children; the NshFlowView itself never unmounts.
export function CanvasStage() {
  return (
    <NshFlowView
      controller={route() === 'uncontrolled' ? undefined : flow}
      nodes={route() === 'uncontrolled' ? UNCONTROLLED_NODES : undefined}
      edges={route() === 'uncontrolled' ? UNCONTROLLED_EDGES : undefined}
      viewport={route() === 'uncontrolled' ? uncontrolledViewport() : undefined}
      minZoom={route() === 'viewport-options' ? viewMinZoom() : undefined}
      maxZoom={route() === 'viewport-options' ? viewMaxZoom() : undefined}
      panOnScroll={route() === 'viewport-options' ? panOnScroll() : undefined}
      panOnScrollMode={route() === 'viewport-options' ? panOnScrollMode() : undefined}
      panOnScrollSpeed={route() === 'viewport-options' ? panOnScrollSpeed() : undefined}
      zoomOnScroll={route() === 'viewport-options' ? zoomOnScroll() : undefined}
      zoomOnPinch={route() === 'viewport-options' ? zoomOnPinch() : undefined}
      zoomOnDoubleClick={route() === 'viewport-options' ? zoomOnDoubleClick() : undefined}
      interactive={route() === 'viewport-options' ? viewInteractive() : undefined}
      panOnDrag={route() === 'viewport-options' ? panOnDrag() : undefined}
      liveGestures
      onLiveGesture={(event) => {
        // The view mounts once, so the prop stays on; only the log is
        // page-bound, or every drag on every page would flood it.
        if (route() === 'events') {
          recordEvent(`live ${Math.round(event.point.x)},${Math.round(event.point.y)}`);
        }
      }}
      translateExtent={
        route() === 'viewport-options' && translateExtentEnabled()
          ? VIEW_TRANSLATE_EXTENT
          : undefined
      }
      onlyRenderVisibleElements={route() === 'viewport-options' ? onlyRenderVisible() : undefined}
      animateViewport={route() === 'viewport-options' ? animateViewport() : undefined}
      fitViewOptions={
        route() === 'viewport-options'
          ? { padding: 0.02, includeHiddenNodes: false, minZoom: 0.5, maxZoom: 2 }
          : undefined
      }
      nodesDraggable={route() === 'interaction' ? nodesDraggable() : undefined}
      nodesConnectable={route() === 'interaction' ? nodesConnectable() : undefined}
      selectNodesOnDrag={route() === 'interaction' ? selectNodesOnDrag() : undefined}
      selectionMode={route() === 'interaction' ? selectionMode() : undefined}
      selectionKeyCode={route() === 'interaction' ? selectionKey() : undefined}
      multiSelectionKeyCode={route() === 'interaction' ? multiSelectionKey() : undefined}
      zoomActivationKeyCode={route() === 'interaction' ? zoomActivationKey() : undefined}
      panActivationKeyCode={route() === 'interaction' ? panActivationKey() : undefined}
      nodesFocusable={route() === 'interaction' ? nodesFocusable() : undefined}
      edgesFocusable={route() === 'interaction' ? edgesFocusable() : undefined}
      disableKeyboardA11y={route() === 'interaction' ? disableKeyboardA11y() : undefined}
      autoPanOnNodeFocus={route() === 'interaction' ? autoPanOnNodeFocus() : undefined}
      deleteKeyCode={route() === 'interaction' ? deleteKey() : undefined}
      elementsSelectable={route() === 'interaction' ? elementsSelectable() : undefined}
      elevateNodesOnSelect={route() === 'interaction' ? elevateNodesOnSelect() : undefined}
      elevateEdgesOnSelect={route() === 'interaction' ? elevateEdgesOnSelect() : undefined}
      edgeInteractionWidth={route() === 'interaction' ? edgeInteractionWidth() : undefined}
      liveTracking={route() === 'interaction' ? liveTracking() : undefined}
      zIndexMode={route() === 'z-index' ? zIndexMode() : undefined}
      autoPanOnNodeDrag={route() === 'interaction' ? autoPanOnNodeDrag() : undefined}
      autoPanOnConnect={route() === 'interaction' ? autoPanOnConnect() : undefined}
      autoPanOnSelection={route() === 'interaction' ? autoPanOnSelection() : undefined}
      autoPanSpeed={route() === 'interaction' ? autoPanSpeed() : undefined}
      ariaLabelConfig={{ flow: 'Zone de flux' }}
      attribution={false}
      selectionOnDrag
      class="flex-1 min-h-0"
      snapToGrid
      snapGrid={GRID}
      nodeExtent={EXTENT}
      connectionRule={
        route() === 'edge-options' ? { maxConnections: 2, mode: connectionMode() } : CONNECTION_RULE
      }
      connectOnClick
      connectionLineKind={route() === 'edge-options' ? connectionLineKind() : undefined}
      connectionLineComponent={route() === 'edge-options' ? customConnectionLine : undefined}
      connectionLineContainerClass={
        route() === 'edge-options' ? OPTION_LINE_CONTAINER_CLASS : undefined
      }
      connectionRadius={route() === 'edge-options' ? OPTION_CONNECTION_RADIUS : undefined}
      reconnectRadius={route() === 'edge-options' ? OPTION_RECONNECT_RADIUS : undefined}
      edgesReconnectable={route() === 'edge-options' ? edgesReconnectable() : undefined}
      defaultMarkerColor="#2563eb"
      connectionLineStyle={{ color: '#2563eb', width: 3, dashed: true }}
      // One renderer for every page: the resizer handles and variant handles
      // inside it follow `route`, so a page change never needs a new node tree.
      renderNode={renderVariantNode}
      beforeDelete={(set) => !set.nodes.some((node) => node.id === 'a')}
      onDelete={(event) => {
        lastDelete.set(
          [...event.nodes.map((node) => node.id), ...event.edges.map((edge) => edge.id)].join(
            ',',
          ) || 'none',
        );
      }}
      onNodeResize={(event) => {
        lastResize.set(
          `${event.node.id} ${Math.round(event.params.width)}x${Math.round(event.params.height)}`,
        );
      }}
      onConnectStart={(event) => {
        lastStart.set(`${event.node}:${event.handle ?? '-'} ${event.kind}`);
        recordEvent(`connect start ${event.node}:${event.handle ?? '-'} ${event.kind}`);
      }}
      onConnect={(event) => {
        lastConnection.set(formatConnection(event.connection));
        recordEvent(`connect ${formatConnection(event.connection)}`);
        flow.setEdges(
          Geometry.addEdgeWithDefaults(event.connection, flow.getEdges(), {
            kind: 'bezier',
          }),
        );
      }}
      onConnectEnd={(event) => {
        lastEnd.set(
          `${event.connection ? formatConnection(event.connection) : 'none'} @ ${event.position.x.toFixed(0)},${event.position.y.toFixed(0)}`,
        );
        recordEvent(
          `connect end ${event.connection ? formatConnection(event.connection) : 'none'}`,
        );
      }}
      onReconnect={(event) => {
        flow.reconnectEdge(event.oldEdge.id, event.connection, { shouldReplaceId: true });
      }}
      onInit={(event) => {
        recordEvent(`init ${event.viewport.zoom.toFixed(2)}`);
      }}
      onError={(error) => {
        recordEvent(`error ${error.id}`);
      }}
      onNodesChange={(changes) => {
        recordEvent(`nchanges ${changes.length}`);
      }}
      onEdgesChange={(changes) => {
        recordEvent(`echanges ${changes.length}`);
      }}
      onNodeClick={(event) => {
        recordEvent(`node click ${event.node.id}`);
      }}
      onEdgeClick={(event) => {
        recordEvent(`edge click ${event.edge.id}`);
      }}
      onNodeContextMenu={(event) => {
        recordEvent(`node context ${event.node.id}`);
      }}
      onEdgeContextMenu={(event) => {
        recordEvent(`edge context ${event.edge.id}`);
      }}
      onPaneScroll={(event) => {
        recordEvent(`scroll ${Math.round(event.delta.y)}`);
      }}
      onNodesDelete={(event) => {
        recordEvent(`nodes delete ${event.nodes.length}`);
      }}
      onEdgesDelete={(event) => {
        recordEvent(`edges delete ${event.edges.length}`);
      }}
      onViewportChange={(event) => {
        if (route() === 'uncontrolled') {
          uncontrolledViewport.set(event.viewport);
        }

        recordEvent(`viewport ${formatViewport(event.viewport)}`);
      }}
      onMoveStart={() => {
        recordEvent('move start');
      }}
      onMove={() => {
        recordEvent('move');
      }}
      onMoveEnd={() => {
        recordEvent('move end');
      }}
      onPanePress={(event) => {
        recordEvent(`pane press ${Math.round(event.position.x)},${Math.round(event.position.y)}`);
      }}
      onPaneContextMenu={(event) => {
        recordEvent(`pane context ${Math.round(event.position.x)},${Math.round(event.position.y)}`);
      }}
      onNodeDoubleClick={(event) => {
        recordEvent(`node double ${event.node.id}`);
      }}
      onEdgeDoubleClick={(event) => {
        recordEvent(`edge double ${event.edge.id}`);
      }}
      onNodeMouseEnter={(event) => {
        recordEvent(`node enter ${event.node.id}`);
      }}
      onNodeMouseLeave={(event) => {
        recordEvent(`node leave ${event.node.id}`);
      }}
      onNodeMouseMove={(event) => {
        recordEvent(`node move ${event.node.id}`);
      }}
      onEdgeMouseEnter={(event) => {
        recordEvent(`edge enter ${event.edge.id}`);
      }}
      onEdgeMouseLeave={(event) => {
        recordEvent(`edge leave ${event.edge.id}`);
      }}
      onEdgeMouseMove={(event) => {
        recordEvent(`edge move ${event.edge.id}`);
      }}
      onPaneMouseEnter={(event) => {
        recordEvent(`pane enter ${Math.round(event.position.x)},${Math.round(event.position.y)}`);
      }}
      onPaneMouseLeave={(event) => {
        recordEvent(`pane leave ${Math.round(event.position.x)},${Math.round(event.position.y)}`);
      }}
      onPaneMouseMove={(event) => {
        recordEvent(`pane move ${Math.round(event.position.x)},${Math.round(event.position.y)}`);
      }}
      onSelectionStart={() => {
        recordEvent('selection start');
      }}
      onSelectionEnd={() => {
        recordEvent('selection end');
      }}
      onSelectionDragStart={(event) => {
        recordEvent(`selection drag start ${event.nodes.length}`);
      }}
      onSelectionDrag={(event) => {
        recordEvent(`selection drag ${event.nodes.length}`);
      }}
      onSelectionDragStop={(event) => {
        recordEvent(`selection drag stop ${event.nodes.length}`);
      }}
      onSelectionContextMenu={(event) => {
        recordEvent(`selection context ${event.nodes.length}`);
      }}
      onNodeDragStart={(event) => {
        recordEvent(`node drag start ${event.node.id}`);
      }}
      onNodeDragStop={(event) => {
        recordEvent(`node drag stop ${event.node.id}`);
      }}
      onNodeResizeStart={(event) => {
        recordEvent(`resize start ${event.node.id}`);
      }}
      onNodeResizeEnd={(event) => {
        recordEvent(`resize end ${event.node.id}`);
      }}
      onReconnectStart={(event) => {
        recordEvent(`reconnect start ${event.edge.id} ${event.side}`);
      }}
      onReconnectEnd={(event) => {
        recordEvent(`reconnect end ${event.edge.id}`);
      }}
      onClickConnectStart={(event) => {
        recordEvent(`click connect start ${event.node}:${event.handle ?? '-'}`);
      }}
      onClickConnectEnd={(event) => {
        recordEvent(
          `click connect end ${event.connection ? formatConnection(event.connection) : 'none'}`,
        );
      }}
      onSelectionChange={(event) => {
        recordEvent(`selection change ${event.nodes.length}/${event.edges.length}`);
      }}
    >
      {route() === 'nodes' || route() === 'resize' ? <NshFlowControls position="topRight" /> : null}
      {route() === 'panels' ? panelOverlays() : null}
      {route() === 'resize-controls' ? resizeControlOverlays() : null}
      {route() === 'registries' ? registryOverlays() : null}
      {route() === 'overlays' ? (
        <>
          <NshFlowBackground variant={grid()} />
          <NshFlowMiniMap
            showEdges={minimapEdges()}
            inversePan={minimapInverse()}
            offsetScale={6}
            onNodePress={(node) => recordMinimapPress(node)}
          />
          <NshFlowAttribution position="bottomLeft" />
          <NshFlowPanel>
            <Text class="text-popover-foreground text-sm">Canvas overlay</Text>
          </NshFlowPanel>
          <NshFlowNodeToolbar>
            <Text class="text-popover-foreground text-xs">Node actions</Text>
          </NshFlowNodeToolbar>
          <NshFlowEdgeToolbar>
            <Text class="text-popover-foreground text-xs">Edge actions</Text>
          </NshFlowEdgeToolbar>
          <NshFlowEdgeText x={375} y={280} label="Edge text" />
          <NshFlowEdgeLabelRenderer>
            <View style={{ position: 'absolute', left: 430, top: 250 }}>
              <Text class="text-muted-foreground text-xs">Edge label</Text>
            </View>
          </NshFlowEdgeLabelRenderer>
          <NshFlowViewportPortal>
            <View style={{ position: 'absolute', left: 600, top: 260 }}>
              <Text class="text-muted-foreground text-xs">Portal badge</Text>
            </View>
          </NshFlowViewportPortal>
        </>
      ) : null}
    </NshFlowView>
  );
}
