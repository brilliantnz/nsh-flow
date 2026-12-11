// The controller class surface, tested directly against the crate.
// The native module can be loaded by the app bundle only, not by a test
// bundle on a native target: this file runs headless only, and the native
// proof runs the app test file (App.test.tsx) instead.

import { expect, open, test } from 'nsh/test';
import {
  Controller,
  Geometry,
  type ControllerEdge,
  type ControllerNode,
  type Viewport,
} from 'nsh-flow';
function closeTo(value: number, expected: number): boolean {
  return Math.abs(value - expected) < 1e-9;
}

test('the controller mutators follow the reference semantics', async () => {
  await open('./App.tsx');

  const flow = new Controller({
    initialNodes: [
      {
        id: 'a',
        x: 10,
        y: 20,
        width: 150,
        height: 56,
        selected: false,
        label: 'A',
        data: { a: 1, b: 2 },
      },
      { id: 'b', x: 300, y: 200, selected: false, data: null },
    ],
    initialEdges: [
      { id: 'e1', source: 'a', target: 'b', selected: false },
      { id: 'e2', source: 'b', target: 'a', selected: false },
    ],
  });

  // Getters read the authored nodes and edges.
  expect(flow.getNodes().length).toBe(2);
  expect(flow.getNode('a')?.x).toBe(10);
  expect(flow.getNode('a')?.label).toBe('A');
  expect(flow.getNode('missing')).toBeNull();
  expect(flow.getEdges().length).toBe(2);
  expect(flow.getEdge('e1')?.target).toBe('b');
  expect(flow.getEdge('missing')).toBeNull();

  // setNodes replaces the graph; addNodes appends only new ids.
  flow.setNodes([{ id: 'a', x: 50, y: 60, selected: true, label: 'A2', data: { kind: 'start' } }]);
  expect(flow.getNodes().length).toBe(1);
  expect(flow.getNode('a')?.x).toBe(50);
  expect(flow.getNode('a')?.label).toBe('A2');

  flow.addNodes([
    { id: 'a', x: 999, y: 999, selected: false, data: null },
    { id: 'c', x: 100, y: 100, selected: false, data: null },
  ]);
  expect(
    flow
      .getNodes()
      .map((node) => node.id)
      .sort(),
  ).toEqual(['a', 'c']);
  expect(flow.getNode('a')?.x).toBe(50);

  // updateNode writes the set fields and leaves the others.
  flow.updateNode('c', { y: 250, selected: true });
  expect(flow.getNode('c')?.x).toBe(100);
  expect(flow.getNode('c')?.y).toBe(250);
  expect(flow.getNode('c')?.selected).toBe(true);

  // updateNodeData merges objects by default and replaces on request.
  flow.updateNodeData('a', { extra: 3 });
  expect(flow.getNode('a')?.data).toEqual({ kind: 'start', label: 'A2', extra: 3 });
  flow.updateNodeData('a', { only: true }, true);
  expect(flow.getNode('a')?.data).toEqual({ only: true });

  // Edges follow the same add/dedupe/update rules.
  flow.setEdges([{ id: 'e1', source: 'a', target: 'c', selected: false }]);
  expect(flow.getEdges().length).toBe(1);
  flow.addEdges([
    { id: 'e1', source: 'x', target: 'y', selected: false },
    { id: 'e3', source: 'c', target: 'a', selected: false },
  ]);
  expect(
    flow
      .getEdges()
      .map((edge) => edge.id)
      .sort(),
  ).toEqual(['e1', 'e3']);
  expect(flow.getEdge('e1')?.source).toBe('a');

  flow.updateEdge('e3', { selected: true, targetHandle: 'in' });
  expect(flow.getEdge('e3')?.selected).toBe(true);
  expect(flow.getEdge('e3')?.targetHandle).toBe('in');
  expect(flow.getEdge('e3')?.source).toBe('c');

  flow.updateEdgeData('e3', { weight: 2 });
  expect(flow.getEdge('e3')?.data).toEqual({ weight: 2 });
  flow.updateEdgeData('e3', { only: true }, true);
  expect(flow.getEdge('e3')?.data).toEqual({ only: true });

  // deleteElements removes the named node, its edges, and the named edge.
  const deletion = flow.deleteElements(['c'], ['e1']);
  expect(deletion.deletedNodes.map((node) => node.id)).toEqual(['c']);
  expect(deletion.deletedEdges.map((edge) => edge.id).sort()).toEqual(['e1', 'e3']);
  expect(flow.getNodes().map((node) => node.id)).toEqual(['a']);
  expect(flow.getEdges()).toEqual([]);

  // Viewport operations need a reported view; the demo reports 1200 × 700.
  expect(flow.viewportInitialized()).toBe(false);
  flow.setViewSize(900, 600);
  expect(flow.viewportInitialized()).toBe(true);

  flow.zoomIn();
  expect(closeTo(flow.getZoom(), 1.2)).toBe(true);
  expect(closeTo(flow.getViewport().x, -90)).toBe(true);
  expect(closeTo(flow.getViewport().y, -60)).toBe(true);
  flow.zoomOut();
  expect(closeTo(flow.getZoom(), 1)).toBe(true);

  flow.zoomTo(4);
  expect(flow.getZoom()).toBe(2);
  flow.zoomTo(0.1);
  expect(flow.getZoom()).toBe(0.5);

  flow.setCenter(100, 50, 1.5);
  expect(flow.getViewport()).toEqual({ x: 300, y: 225, zoom: 1.5 });

  flow.fitBounds({ x: 0, y: 0, width: 800, height: 600 });
  expect(closeTo(flow.getZoom(), 0.9)).toBe(true);
  expect(closeTo(flow.getViewport().x, 90)).toBe(true);
  expect(closeTo(flow.getViewport().y, 30)).toBe(true);

  flow.setNodes([{ id: 'big', x: 0, y: 0, width: 800, height: 600, selected: false, data: null }]);
  flow.fitView();
  expect(closeTo(flow.getZoom(), 0.9)).toBe(true);

  flow.setViewport({ x: 1, y: 2, zoom: 9 });
  expect(flow.getViewport()).toEqual({ x: 1, y: 2, zoom: 2 });

  const bounds = flow.getNodesBounds();
  expect(bounds).toEqual({ x: 0, y: 0, width: 800, height: 600 });

  const snapshot = flow.toSnapshot();
  expect(snapshot.nodes.map((node) => node.id)).toEqual(['big']);
  expect(snapshot.viewport).toEqual(flow.getViewport());
});

test('the controller notifies its listeners and stops them', async () => {
  const app = await open('./App.tsx', { clock: {} });

  const flow = new Controller({ initialNodes: [], initialEdges: [] });
  // Viewport writes wait for the first reported size, so report one before
  // the listener test's write.
  flow.setViewSize(900, 600);
  const nodesSeen: ControllerNode[][] = [];
  const edgesSeen: ControllerEdge[][] = [];
  const viewportsSeen: Viewport[] = [];

  const stopNodes = flow.onNodesChange((nodes) => nodesSeen.push(nodes));
  const stopEdges = flow.onEdgesChange((edges) => edgesSeen.push(edges));
  const stopViewport = flow.onViewportChange((viewport) => viewportsSeen.push(viewport));

  flow.addNodes([{ id: 'a', x: 1, y: 2, selected: false, data: null }]);
  flow.addEdges([{ id: 'e', source: 'a', target: 'b', selected: false }]);
  flow.setViewport({ x: 5, y: 6, zoom: 1.5 });

  await app.waitUntil(
    () => nodesSeen.length === 1 && edgesSeen.length === 1 && viewportsSeen.length === 1,
  );
  expect(nodesSeen[0].map((node) => node.id)).toEqual(['a']);
  expect(edgesSeen[0].map((edge) => edge.id)).toEqual(['e']);
  expect(viewportsSeen[0]).toEqual({ x: 5, y: 6, zoom: 1.5 });

  // Pause the manual clock at the confirmed counts, then step exactly the
  // 10ms the old sleep waited: `runFor` resolves once the app is quiet, so a
  // notification the stopped listeners wrongly posted would be delivered on
  // the way and the counts would move before they are asserted.
  app.clock?.pause();

  stopNodes();
  stopEdges();
  stopViewport();

  flow.updateNode('a', { x: 9 });
  flow.updateEdge('e', { selected: true });
  flow.setViewport({ x: 7, y: 8, zoom: 1.5 });
  await app.clock?.runFor(10);

  expect(nodesSeen.length).toBe(1);
  expect(edgesSeen.length).toBe(1);
  expect(viewportsSeen.length).toBe(1);

  // No-op mutations notify no one: unknown ids and duplicate adds.
  const stops = [
    flow.onNodesChange((nodes) => nodesSeen.push(nodes)),
    flow.onEdgesChange((edges) => edgesSeen.push(edges)),
    flow.onViewportChange((viewport) => viewportsSeen.push(viewport)),
  ];
  flow.updateNode('ghost', { x: 1 });
  flow.updateEdge('ghost', { selected: true });
  flow.addNodes([{ id: 'a', x: 1, y: 2, selected: false, data: null }]);
  flow.setViewport({ x: 7, y: 8, zoom: NaN });
  // Same paused clock: step another exact 10ms so any wrongly posted no-op
  // notification is delivered before the counts are asserted again.
  await app.clock?.runFor(10);

  expect(nodesSeen.length).toBe(1);
  expect(edgesSeen.length).toBe(1);
  expect(viewportsSeen.length).toBe(1);
  stops.forEach((stop) => stop());
});

test('the controller round-trips the per-node draggable override', async () => {
  await open('./App.tsx');

  const flow = new Controller({
    initialNodes: [
      { id: 'a', x: 0, y: 0, selected: false, draggable: false, data: null },
      { id: 'b', x: 100, y: 100, selected: false, draggable: true, data: null },
      { id: 'c', x: 200, y: 200, selected: false, data: null },
    ],
    initialEdges: [],
  });

  expect(flow.getNode('a')?.draggable).toBe(false);
  expect(flow.getNode('b')?.draggable).toBe(true);
  expect(flow.getNode('c')?.draggable).toBeNull();

  // An update writes it; unset fields and nodes keep their value.
  flow.updateNode('a', { draggable: true });
  expect(flow.getNode('a')?.draggable).toBe(true);
  flow.updateNode('a', { x: 10 });
  expect(flow.getNode('a')?.draggable).toBe(true);
  flow.updateNode('c', { draggable: false });
  expect(flow.getNode('c')?.draggable).toBe(false);

  // setNodes replaces the overrides; addNodes carries them; delete removes
  // them with the node.
  flow.setNodes([{ id: 'd', x: 0, y: 0, selected: false, draggable: false, data: null }]);
  expect(flow.getNode('d')?.draggable).toBe(false);
  flow.addNodes([{ id: 'e', x: 50, y: 50, selected: false, draggable: true, data: null }]);
  expect(flow.getNode('e')?.draggable).toBe(true);
  expect(flow.getNode('d')?.draggable).toBe(false);

  flow.deleteElements(['e'], []);
  expect(flow.getNode('e')).toBeNull();
});

test('Geometry exposes the viewport and edge-id helpers', async () => {
  await open('./App.tsx');

  const zoomed = Geometry.zoomAroundPoint({ x: 0, y: 0, zoom: 1 }, 450, 300, 1.2);
  expect(closeTo(zoomed.zoom, 1.2)).toBe(true);
  expect(closeTo(zoomed.x, -90)).toBe(true);
  expect(closeTo(zoomed.y, -60)).toBe(true);

  const screen = Geometry.flowToScreen({ x: 40, y: -10, zoom: 1.7 }, 10, 20);
  expect(closeTo(screen.x, 57)).toBe(true);
  expect(closeTo(screen.y, 24)).toBe(true);

  const flowPoint = Geometry.screenToFlow({ x: 40, y: -10, zoom: 1.7 }, screen.x, screen.y);
  expect(closeTo(flowPoint.x, 10)).toBe(true);
  expect(closeTo(flowPoint.y, 20)).toBe(true);

  expect(Geometry.edgeId({ source: 'a', target: 'b' })).toBe('nshf-edge__a[]->b[]');

  const edges = Geometry.addEdge({ source: 'a', target: 'b' }, []);
  expect(edges.length).toBe(1);
  expect(edges[0].id).toBe('nshf-edge__a[]->b[]');
  expect(edges[0].selected).toBe(false);
  expect(Geometry.addEdge({ source: 'a', target: 'b' }, edges).length).toBe(1);
  expect(Geometry.addEdge({ source: '', target: 'b' }, []).length).toBe(0);

  const flow = new Controller({});
  expect(flow.edgeId({ source: 'a', target: 'bc' })).toBe('nshf-edge__a[]->bc[]');
  expect(flow.edgeId({ source: 'ab', target: 'c' })).toBe('nshf-edge__ab[]->c[]');
  expect(flow.edgeId({ source: 'a', sourceHandle: 'out', target: 'b', targetHandle: 'in' })).toBe(
    'nshf-edge__a[out]->b[in]',
  );
  expect(flow.edgeId({ source: 'a[b', target: 'c' })).toBe('nshf-edge__a\\[b[]->c[]');

  const legacy = new Controller({ edgeIdFormat: 'legacy' });
  expect(legacy.edgeId({ source: 'a', sourceHandle: 'b', target: 'c' })).toBe('nshf-edge__ab-c');
});

test('Geometry.reconnectEdge regenerates or keeps the id', async () => {
  await open('./App.tsx');

  const old: ControllerEdge = {
    id: 'e1',
    source: 'a',
    sourceHandle: 'out',
    target: 'b',
    targetHandle: 'in',
    selected: true,
    data: { kept: true },
  };
  const other: ControllerEdge = { id: 'e2', source: 'b', target: 'c', selected: false };
  const connection = { source: 'a', sourceHandle: 'out', target: 'c', targetHandle: 'in' };

  const regenerated = Geometry.reconnectEdge(old, connection, [old, other], {
    shouldReplaceId: true,
  });
  expect(regenerated.length).toBe(2);
  expect(regenerated[0].id).toBe('e2');
  expect(regenerated[1].id).toBe('nshf-edge__a[out]->c[in]');
  expect(regenerated[1].source).toBe('a');
  expect(regenerated[1].target).toBe('c');
  expect(regenerated[1].targetHandle).toBe('in');
  expect(regenerated[1].selected).toBe(true);
  expect(regenerated[1].data).toEqual({ kept: true });

  const kept = Geometry.reconnectEdge(old, connection, [old, other], { shouldReplaceId: false });
  expect(kept[0].id).toBe('e2');
  expect(kept[1].id).toBe('e1');

  // An unknown old edge, or a connection missing an endpoint, is a no-op.
  expect(
    Geometry.reconnectEdge({ ...old, id: 'missing' }, connection, [old], { shouldReplaceId: true })
      .length,
  ).toBe(1);
  expect(
    Geometry.reconnectEdge(old, { source: '', target: 'c' }, [old], { shouldReplaceId: true })[0]
      .target,
  ).toBe('b');
  expect(
    Geometry.reconnectEdge(old, { source: 'a', target: '' }, [old], { shouldReplaceId: true })[0]
      .target,
  ).toBe('b');
});

test('Controller.reconnectEdge appends and can keep the id', async () => {
  await open('./App.tsx');

  const flow = new Controller({
    initialEdges: [
      {
        id: 'e1',
        source: 'a',
        sourceHandle: 'out',
        target: 'b',
        targetHandle: 'in',
        selected: true,
        kind: 'step',
        markerEnd: { kind: 'arrowClosed' },
        data: { kept: true },
      },
      { id: 'e2', source: 'b', target: 'c', selected: false },
    ],
  });

  expect(flow.reconnectEdge('e1', { source: 'a', target: 'c' }, { shouldReplaceId: false })).toBe(
    true,
  );
  let edges = flow.getEdges();
  expect(edges[0].id).toBe('e2');
  expect(edges[1].id).toBe('e1');
  expect(edges[1].target).toBe('c');
  expect(edges[1].kind).toBe('step');
  expect(edges[1].markerEnd?.kind).toBe('arrowClosed');
  expect(edges[1].data).toEqual({ kept: true });

  expect(flow.reconnectEdge('e1', { source: 'a', target: 'd' }, { shouldReplaceId: true })).toBe(
    true,
  );
  edges = flow.getEdges();
  expect(edges[0].id).toBe('e2');
  expect(edges[1].id).toBe('nshf-edge__a[]->d[]');
  expect(edges[1].target).toBe('d');
  expect(
    flow.reconnectEdge('missing', { source: 'a', target: 'c' }, { shouldReplaceId: true }),
  ).toBe(false);
});

test('a patch keeps, sets and clears fields', async () => {
  await open('./App.tsx');

  const flow = new Controller({
    initialNodes: [
      { id: 'parent', x: 100, y: 50, width: 200, height: 100, selected: false, data: null },
      { id: 'parent2', x: 200, y: 150, width: 200, height: 100, selected: false, data: null },
      {
        id: 'child',
        x: 10,
        y: 5,
        width: 50,
        height: 20,
        selected: false,
        parentId: 'parent',
        data: null,
      },
    ],
    initialEdges: [{ id: 'e', source: 'parent', target: 'child', selected: false, data: null }],
  });

  // An absent field is kept.
  flow.updateNode('child', { selected: true });
  expect(flow.getNode('child')?.parentId).toBe('parent');
  expect(flow.getNode('child')?.selected).toBe(true);

  // A value is written, and the measured box follows the new parent.
  flow.updateNode('child', { parentId: 'parent2' });
  expect(flow.getNode('child')?.parentId).toBe('parent2');
  const reparented = flow.measure(['child']);
  expect(reparented[0].x).toBe(210);
  expect(reparented[0].y).toBe(155);

  // null clears the parent, and the measured box returns to the node's own
  // position now that it is a root.
  flow.updateNode('child', { parentId: null });
  expect(flow.getNode('child')?.parentId ?? null).toBeNull();
  const boxed = flow.measure(['child']);
  expect(boxed[0].x).toBe(10);
  expect(boxed[0].y).toBe(5);

  // The same tri-state applies to edge patches.
  flow.updateEdge('e', { markerEnd: { kind: 'arrowClosed' } });
  expect(flow.getEdge('e')?.markerEnd?.kind).toBe('arrowClosed');
  flow.updateEdge('e', { markerEnd: null });
  expect(flow.getEdge('e')?.markerEnd ?? null).toBeNull();
  flow.updateEdge('e', { selected: true });
  expect(flow.getEdge('e')?.selected).toBe(true);

  // Label follows the same set/clear round-trip.
  flow.updateNode('child', { label: 'Child' });
  expect(flow.getNode('child')?.label).toBe('Child');
  flow.updateNode('child', { label: null });
  expect(flow.getNode('child')?.label ?? null).toBeNull();

  // Null clears one position axis to 0 and leaves the other alone.
  flow.updateNode('child', { x: null });
  expect(flow.getNode('child')?.x).toBe(0);
  expect(flow.getNode('child')?.y).toBe(5);
  flow.updateNode('child', { y: null });
  expect(flow.getNode('child')?.x).toBe(0);
  expect(flow.getNode('child')?.y).toBe(0);

  // For data, null is a payload value rather than a clear.
  flow.updateEdge('e', { data: null });
  expect(flow.getEdge('e')?.data).toBeNull();
});

test('updateNode applies a label to the new data payload', async () => {
  await open('./App.tsx');

  const flow = new Controller({
    initialNodes: [
      { id: 'a', x: 0, y: 0, selected: false, label: 'Old', data: { stale: 1, label: 'Old' } },
    ],
    initialEdges: [],
  });

  // One patch carrying both fields: the label lands on the new payload, and
  // no keys from the old payload survive.
  flow.updateNode('a', { data: { fresh: true }, label: 'New' });
  expect(flow.getNode('a')?.data).toEqual({ fresh: true, label: 'New' });
  expect(flow.getNode('a')?.label).toBe('New');
});
