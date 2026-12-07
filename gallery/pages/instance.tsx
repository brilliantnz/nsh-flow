import { Scroll, View } from 'nsh';
import {
  formatViewport,
  instanceDeleteElements,
  instanceEdgeId,
  instanceFitBounds,
  instanceGetEdge,
  instanceGetEdges,
  instanceGetIntersectingNodes,
  instanceGetIntersectingNodesIn,
  instanceGetNode,
  instanceGetNodeConnections,
  instanceGetNodes,
  instanceGetNodesBounds,
  instanceGetZoom,
  instanceIsNodeIntersecting,
  instanceMeasure,
  instanceResult,
  instanceSetCenter,
  instanceSetViewSize,
  instanceToSnapshot,
  instanceUpdateEdge,
  instanceUpdateEdgeData,
  instanceUpdateNode,
  instanceUpdateNodeData,
  instanceViewportInitialized,
  instanceZoomTo,
  viewport,
} from '../state';
import { readout, textAction } from '../ui';
import { Page, Section } from '../ui/layout';

export function InstancePage() {
  return (
    <Page
      title="Controller"
      description="Every Controller method a TSX app can call here. addNodes, addEdges, setNodes, setEdges, reconnectEdge and the viewport setters are demonstrated by the Nodes, Edges and Viewport pages; dispose is not bound because it would free the shared controller."
    >
      <Section
        title="Methods"
        description="Each button runs one method and writes its result into the scrollable readout; the viewport line stays live."
      >
        <View class="flex-row flex-wrap items-center gap-2">
          {textAction({ testID: 'int-get-nodes', label: 'getNodes', onPress: instanceGetNodes })}
          {textAction({ testID: 'int-get-node', label: 'getNode', onPress: instanceGetNode })}
          {textAction({
            testID: 'int-get-connections',
            label: 'getNodeConnections',
            onPress: instanceGetNodeConnections,
          })}
          {textAction({
            testID: 'int-get-intersecting',
            label: 'getIntersectingNodes',
            onPress: instanceGetIntersectingNodes,
          })}
          {textAction({
            testID: 'int-get-intersecting-in',
            label: 'getIntersectingNodesIn',
            onPress: instanceGetIntersectingNodesIn,
          })}
          {textAction({
            testID: 'int-is-intersecting',
            label: 'isNodeIntersecting',
            onPress: instanceIsNodeIntersecting,
          })}
          {textAction({ testID: 'int-measure', label: 'measure', onPress: instanceMeasure })}
          {textAction({ testID: 'int-get-edges', label: 'getEdges', onPress: instanceGetEdges })}
          {textAction({ testID: 'int-get-edge', label: 'getEdge', onPress: instanceGetEdge })}
          {textAction({ testID: 'int-edge-id', label: 'edgeId', onPress: instanceEdgeId })}
          {textAction({
            testID: 'int-nodes-bounds',
            label: 'getNodesBounds',
            onPress: instanceGetNodesBounds,
          })}
          {textAction({
            testID: 'int-viewport-initialized',
            label: 'viewportInitialized',
            onPress: instanceViewportInitialized,
          })}
          {textAction({
            testID: 'int-update-node',
            label: 'updateNode',
            onPress: instanceUpdateNode,
          })}
          {textAction({
            testID: 'int-update-node-data',
            label: 'updateNodeData',
            onPress: instanceUpdateNodeData,
          })}
          {textAction({
            testID: 'int-update-edge',
            label: 'updateEdge',
            onPress: instanceUpdateEdge,
          })}
          {textAction({
            testID: 'int-update-edge-data',
            label: 'updateEdgeData',
            onPress: instanceUpdateEdgeData,
          })}
          {textAction({
            testID: 'int-delete-elements',
            label: 'deleteElements',
            onPress: instanceDeleteElements,
          })}
          {textAction({
            testID: 'int-snapshot',
            label: 'toSnapshot',
            onPress: instanceToSnapshot,
          })}
          {textAction({
            testID: 'int-get-zoom',
            label: 'getZoom',
            onPress: instanceGetZoom,
          })}
          {textAction({ testID: 'int-zoom-to', label: 'zoomTo', onPress: instanceZoomTo })}
          {textAction({
            testID: 'int-set-center',
            label: 'setCenter',
            onPress: instanceSetCenter,
          })}
          {textAction({
            testID: 'int-fit-bounds',
            label: 'fitBounds',
            onPress: instanceFitBounds,
          })}
          {textAction({
            testID: 'int-set-view-size',
            label: 'setViewSize',
            onPress: instanceSetViewSize,
          })}
        </View>
        <Scroll class="h-16">
          <View class="gap-1">
            {readout('instance-readout', () => instanceResult())}
            {readout('viewport-readout', () => formatViewport(viewport()))}
          </View>
        </Scroll>
      </Section>
    </Page>
  );
}
