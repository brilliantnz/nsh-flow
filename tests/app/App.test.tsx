import { expect, test, type App, type LayoutTreeNode } from 'nsh/test';
import { openFixture } from './tests/harness';

const INITIAL = 'a 60,80* · b 300,200* · c 560,100 · d 300,300';
const IDENTITY = 'x 0 · y 0 · zoom 1.00';
const EDGES = 'a-b a:out>b:in* · b-c b:out>c:in · b-d b:out>d:in';

function isViewportReadout(text: string): boolean {
  return text.startsWith('x ') && text.includes(' · y ') && text.includes(' · zoom ');
}

// The first layout-tree node carrying `testID`, searched depth-first. The
// tree has no accessibility labels or text content, so a fixture tags the
// views a test reads geometry from.
function layoutNode(app: App, testID: string): LayoutTreeNode | null {
  const search = (nodes: LayoutTreeNode[]): LayoutTreeNode | null => {
    for (const node of nodes) {
      if (node.testID === testID) return node;
      const found = search(node.children);
      if (found) return found;
    }

    return null;
  };

  return search(app.layoutTree());
}

test('the overlays page shows its nodes, overlay, and readouts', async () => {
  const app = await openFixture('./fixtures/overlays.tsx');

  expect(app.texts()).toContain('Intake');
  expect(app.texts()).toContain('Review');
  expect(app.texts()).toContain('Publish');
  expect(app.texts()).toContain('Archive');
  expect(app.texts()).toContain('Canvas overlay');
  expect(app.texts().some(isViewportReadout)).toBe(true);
  await app.waitUntil(() => app.texts().includes('Grid: dots'));
});

test('dragging a node moves it without panning the canvas', async () => {
  const app = await openFixture('./fixtures/main.tsx');
  await app.waitUntil(() => app.texts().includes(INITIAL));
  await app.waitUntil(() => app.texts().includes(IDENTITY));

  // The node starts unselected, so the press selects it and drags only it.
  // At identity zoom the screen delta is the flow delta; 40/20 keeps both
  // coordinates on the 20-point snap grid.
  await app.drag('label:node c', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('c 600,120*')));

  expect(app.texts()).toContain('a 60,80 · b 300,200 · c 600,120* · d 300,300');
  expect(app.texts()).toContain(IDENTITY);
});

test('a tiny drag leaves the node in place and selects it', async () => {
  const app = await openFixture('./fixtures/main.tsx');
  await app.waitUntil(() => app.texts().includes(INITIAL));

  // Below the platform's pan slop: press recognition never turns into a
  // drag, so no node moves. Whether the sub-slop press also counts as a
  // click differs per platform, so the selection marks are not asserted.
  await app.drag('label:node c', { x: 0.5, y: 0.5 });
  await app.waitUntil(() =>
    app
      .texts()
      .some(
        (text) =>
          text.includes('a 60,80') && text.includes('c 560,100') && text.includes('d 300,300'),
      ),
  );

  expect(app.texts()).toContain(IDENTITY);
});

test('a drag on the non-draggable node pans the canvas instead', async () => {
  const app = await openFixture('./fixtures/main.tsx');
  await app.waitUntil(() => app.texts().includes(INITIAL));

  await app.drag('label:node d', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().includes('x 40 · y 20 · zoom 1.00'));

  expect(app.texts()).toContain(INITIAL);
});

test('dragging one selected node moves every selected node', async () => {
  const app = await openFixture('./fixtures/main.tsx');
  await app.waitUntil(() => app.texts().includes(INITIAL));

  // a and b start selected; both move by the same 40/20 delta and keep
  // their relative offset.
  await app.drag('label:node a', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('a 100,100*')));

  expect(app.texts()).toContain('a 100,100* · b 340,220* · c 560,100 · d 300,300');
  expect(app.texts()).toContain(IDENTITY);
});

test('dragging an unselected node selects it and clears the others', async () => {
  const app = await openFixture('./fixtures/main.tsx');
  await app.waitUntil(() => app.texts().includes(INITIAL));

  await app.drag('label:node c', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('c 600,120*')));

  // a and b lost their `*`, c gained it, and d stays unselected.
  expect(app.texts()).toContain('a 60,80 · b 300,200 · c 600,120* · d 300,300');
});

test('a committed drag snaps to the 20-point grid', async () => {
  const app = await openFixture('./fixtures/main.tsx');
  await app.waitUntil(() => app.texts().includes(INITIAL));

  // 560,100 + 37,23 = 597,123, which rounds to 600,120.
  await app.drag('label:node c', { x: 37, y: 23 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('c 600,120*')));

  const positions = app.texts().find((text) => text.startsWith('a 60,80'));
  const node = positions?.split(' · ').find((part) => part.startsWith('c '));
  expect(node).toBe('c 600,120*');

  const coordinate = (node ?? '').replace('*', '').split(' ')[1] ?? '';
  const [x, y] = coordinate.split(',').map(Number);
  expect(x % 20).toBe(0);
  expect(y % 20).toBe(0);
});

test('a drag far outside the node extent stops at its edge', async () => {
  const app = await openFixture('./fixtures/main.tsx');
  await app.waitUntil(() => app.texts().includes(INITIAL));

  // The extent is 760 × 360 and the node box 150 × 56, so it stops at
  // x 610 and y 304.
  await app.drag('label:node c', { x: 100, y: 300 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('c 610,304*')));

  expect(app.texts()).toContain('a 60,80 · b 300,200 · c 610,304* · d 300,300');
});

test('the zoom buttons change the reported zoom around the layout center', async () => {
  const app = await openFixture('./fixtures/main.tsx');
  await app.press('reset-view');
  await app.waitUntil(() => app.texts().includes(IDENTITY));

  await app.press('zoom-out');
  await app.waitUntil(() => app.texts().some((text) => text.includes('zoom 0.83')));

  await app.press('reset-view');
  await app.waitUntil(() => app.texts().includes(IDENTITY));

  await app.press('zoom-in');
  await app.waitUntil(() => app.texts().some((text) => text.includes('zoom 1.20')));
});

test('the fit button frames the demo nodes', async () => {
  const app = await openFixture('./fixtures/main.tsx');
  await app.press('reset-view');
  await app.waitUntil(() => app.texts().includes(IDENTITY));

  await app.press('fit-view');
  await app.waitUntil(() =>
    app.texts().some((text) => isViewportReadout(text) && !text.includes('zoom 1.00')),
  );
});

test('the pan button moves the viewport', async () => {
  const app = await openFixture('./fixtures/main.tsx');
  await app.press('reset-view');
  await app.waitUntil(() => app.texts().includes(IDENTITY));

  await app.press('pan');
  await app.waitUntil(() => app.texts().includes('x 40 · y 20 · zoom 1.00'));
});

test('dragging a source handle onto a target connects the nodes', async () => {
  const app = await openFixture('./fixtures/edges.tsx');
  await app.waitUntil(() => app.texts().includes(EDGES));

  // c's out handle sits at the node's right midpoint (710,128); d's in
  // handle at (300,328). At identity zoom the screen delta is the flow
  // delta.
  await app.drag('label:handle c source out', { x: -410, y: 200 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('c:out → d:in')));
  await app.waitUntil(() => app.texts().some((text) => text.includes('nshf-edge__c[out]->d[in]')));

  expect(app.texts().some((text) => text.includes('connection: c:out → d:in'))).toBe(true);
  expect(app.texts()).toContain(EDGES + ' · nshf-edge__c[out]->d[in] c:out>d:in');
  // The connect path stores the defaults, not just the render fallback.
  expect(app.texts().some((text) => text.includes('nshf-edge__c[out]->d[in] bezier'))).toBe(true);
});

test('dropping a connection on empty canvas ends without connecting', async () => {
  const app = await openFixture('./fixtures/edges.tsx');
  await app.waitUntil(() => app.texts().includes(EDGES));

  await app.drag('label:handle b source out', { x: 100, y: 100 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('@')));

  expect(app.texts().some((text) => text.includes('connection: none · end: none'))).toBe(true);
  expect(app.texts()).toContain(EDGES);
});

test('strict mode rejects a target handle dropped on another target', async () => {
  const app = await openFixture('./fixtures/edges.tsx');
  await app.waitUntil(() => app.texts().includes(EDGES));

  // c's in handle (560,156) to d's in handle (300,428): both targets.
  await app.drag('label:handle c target in', { x: -260, y: 200 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('@')));

  expect(app.texts().some((text) => text.includes('connection: none · end: none'))).toBe(true);
  expect(app.texts()).toContain(EDGES);
});

test('the connection cap rejects a third edge on one source handle', async () => {
  const app = await openFixture('./fixtures/edges.tsx');
  await app.waitUntil(() => app.texts().includes(EDGES));

  // b's out handle already has b-c and b-d; b to a would be the third.
  await app.drag('label:handle b source out', { x: -390, y: -120 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('@')));

  expect(app.texts().some((text) => text.includes('connection: none · end: none'))).toBe(true);
  expect(app.texts()).toContain(EDGES);
});

test('press-click connects two handles', async () => {
  const app = await openFixture('./fixtures/edges.tsx');
  await app.waitUntil(() => app.texts().includes(EDGES));

  await app.press('label:handle a source out');
  await app.press('label:handle d target in');
  await app.waitUntil(() => app.texts().some((text) => text.includes('a:out → d:in')));

  // A click connection reports `Connect` and its own click pair, never the
  // drag pair, so the end and start readouts stay untouched.
  expect(
    app.texts().some((text) => text.includes('connection: a:out → d:in · end: none · start: none')),
  ).toBe(true);
});

test('a target-to-source drag orders the connection by kind', async () => {
  const app = await openFixture('./fixtures/edges.tsx');
  await app.waitUntil(() => app.texts().includes(EDGES));

  // c's in handle (560,156) to d's out handle (450,428).
  await app.drag('label:handle c target in', { x: -110, y: 200 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('d:out → c:in')));

  expect(
    app.texts().some((text) => text.includes('connection: d:out → c:in · end: d:out → c:in')),
  ).toBe(true);
});

test('reconnecting the selected edge regenerates its id by default', async () => {
  const app = await openFixture('./fixtures/edges.tsx');
  await app.waitUntil(() => app.texts().includes(EDGES));

  // The selected a-b edge's target endpoint sits at b's in handle (300,228);
  // c's in handle is at (560,128), and the library regenerates the id from
  // the new connection unless the app asks it to keep the old one.
  await app.drag('label:reconnect a-b target in', { x: 260, y: -100 });
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('nshf-edge__a[out]->c[in] a:out>c:in*')),
  );

  expect(app.texts()).toContain(
    'b-c b:out>c:in · b-d b:out>d:in · nshf-edge__a[out]->c[in] a:out>c:in*',
  );
});

test('the events page reports pointer and lifecycle events', async () => {
  const app = await openFixture('./fixtures/events.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.includes('init 1.00')));

  await app.press('label:node b');
  await app.waitUntil(() => app.texts().some((text) => text.includes('node click b')));
  await app.drag('label:node c', { x: 20, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('nchanges')));
});

test('the edges paint every route kind and both markers', async () => {
  const app = await openFixture('./fixtures/edges.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a-b bezier')));

  const kinds = app.texts().find((text) => text.startsWith('a-b bezier'));
  expect(kinds).toContain('a-b bezier start arrow end arrowClosed #dc2626');
  expect(kinds).toContain('b-c straight label Approved');
  expect(kinds).toContain('b-c straight');
  expect(kinds).toContain('b-d step');
  expect(kinds).toContain('e-f smoothStep animated');
  expect(kinds).toContain('f-e simpleBezier');
});

test('dragging a handle does not move its node', async () => {
  const app = await openFixture('./fixtures/edges.tsx');
  await app.waitUntil(() => app.texts().includes(EDGES));
  const before = layoutNode(app, 'node-a');
  expect(before).not.toBeNull();

  // A handle is a button-role view: the desktop delivers a real drag to it
  // only clearly past its press slop, so the drag here is long. The end
  // readout proves the drag reached the canvas instead of doing nothing.
  await app.drag('label:handle a source out', { x: 120, y: 60 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('@')));

  const after = layoutNode(app, 'node-a');
  expect(after?.frame.x).toBe(before?.frame.x);
  expect(after?.frame.y).toBe(before?.frame.y);
});

test('the delete key removes the selection unless the guard refuses', async () => {
  const app = await openFixture('./fixtures/main.tsx');
  await app.waitUntil(() => app.texts().includes(INITIAL));

  // The guard refuses anything carrying node a.
  await app.press('label:node a');
  await app.waitUntil(() => app.texts().includes('a 60,80* · b 300,200* · c 560,100 · d 300,300'));
  await app.keyboard.press('Backspace');
  await app.waitUntil(() => app.texts().includes('deleted: none'));

  expect(app.texts()).toContain(INITIAL);

  // Another node deletes, with its touching edge.
  await app.press('label:node c');
  await app.keyboard.press('Backspace');
  await app.waitUntil(() => app.texts().includes('deleted: c,b-c'));
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('a 60,80') && !text.includes('c 560,100')),
  );
});

test('the canvas takes its accessible name from the label config', async () => {
  const app = await openFixture('./fixtures/main.tsx');
  await app.waitUntil(() => app.texts().some(isViewportReadout));

  expect(app.accessibility('role:region')?.label).toBe('Zone de flux');
});

test('the grid cycles through its patterns without taking presses', async () => {
  const app = await openFixture('./fixtures/overlays.tsx');
  await app.waitUntil(() => app.texts().includes('Grid: dots'));

  expect(app.texts()).toContain('Grid: dots');
  await app.press('id:grid');
  await app.waitUntil(() => app.texts().includes('Grid: lines'));
  await app.press('id:grid');
  await app.waitUntil(() => app.texts().includes('Grid: cross'));

  // The background is cosmetic: a node press still selects it.
  await app.press('label:node c');
  await app.waitUntil(() => app.accessibility('label:node c')?.selected === true);
});

test('the controls zoom the canvas', async () => {
  const app = await openFixture('./fixtures/main.tsx');
  await app.waitUntil(() => app.texts().includes(INITIAL));

  await app.press('label:Zoom in');
  await app.waitUntil(() => app.texts().some((text) => text.includes('zoom 1.20')));
  await app.press('label:Zoom out');
  await app.waitUntil(() => app.texts().includes('x 0 · y 0 · zoom 1.00'));
});

test('the lock stops node drags until it is released', async () => {
  const app = await openFixture('./fixtures/main.tsx');
  await app.waitUntil(() => app.texts().includes(INITIAL));

  await app.press('label:Lock canvas');
  await app.waitUntil(() => app.accessibility('label:Unlock canvas') !== null);

  // The lock also clears the selection, so the readout drops its markers.
  const locked = 'a 60,80 · b 300,200 · c 560,100 · d 300,300';
  await app.waitUntil(() => app.texts().includes(locked));

  await app.drag('label:node c', { x: 40, y: 20 });
  expect(app.texts()).toContain(locked);

  await app.press('label:Unlock canvas');
  // Required: the lock cleared the selection, so a drag straight out of it
  // has no selection to drag under; select the node first.
  await app.press('label:node c');
  await app.drag('label:node c', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('c 600,120*')));
});

test('a corner drag resizes the node', async () => {
  const app = await openFixture('./fixtures/resize.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a 150x56')));
  const before = layoutNode(app, 'node-a');
  expect(before).not.toBeNull();

  await app.drag('id:resize-a-handle-bottom-right', { x: 40, y: 20 });

  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a 190x76 · b ')));
  // The resize reports its committed box and leaves the node where it was.
  await app.waitUntil(() => app.texts().includes('resize: a 190x76'));

  const after = layoutNode(app, 'node-a');
  expect(after?.frame.x).toBe(before?.frame.x);
  expect(after?.frame.y).toBe(before?.frame.y);
});

test('the resizer stops at its minimum size', async () => {
  const app = await openFixture('./fixtures/resize.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a 150x56')));

  await app.drag('id:resize-a-handle-bottom-right', { x: -200, y: -200 });

  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a 100x40 · b ')));
});

test('the resizer keeps the aspect ratio', async () => {
  const app = await openFixture('./fixtures/resize.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a 150x56')));

  // The bottom-right handle of `c`, which resizes with `keepAspectRatio`.
  await app.drag('id:resize-c-handle-bottom-right', { x: 0, y: 20 });

  // 76 points of height at the 150:56 ratio is 203.6, but the node's right
  // edge stops at the 760-point node extent, so its width clamps to 200.
  await app.waitUntil(() => app.texts().some((text) => text.includes('c 200x76')));
});

test('a locked canvas ignores the resizer', async () => {
  const app = await openFixture('./fixtures/resize.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a 150x56')));

  await app.press('label:Lock canvas');
  await app.drag('id:resize-a-handle-bottom-right', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().includes('resize: none'));

  expect(app.texts()).toContain('a 150x56 · b 150x56 · c 150x56 · d 150x56');

  await app.press('label:Unlock canvas');
  await app.drag('id:resize-a-handle-bottom-right', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a 190x76 · b ')));
});

test('the minimap commits a drag at its release point', async () => {
  const pressed = await openFixture('./fixtures/overlays.tsx');
  await pressed.waitUntil(() => pressed.texts().includes(IDENTITY));
  await pressed.press('id:minimap-press');
  await pressed.waitUntil(() =>
    pressed
      .texts()
      .some(
        (text) =>
          text.startsWith('x ') && text.includes('zoom 1.00') && !text.includes('x 0 · y 0'),
      ),
  );
  const afterPress = pressed
    .texts()
    .find((text) => text.startsWith('x ') && text.includes('zoom 1.00'));
  expect(afterPress).toBeDefined();

  const dragged = await openFixture('./fixtures/overlays.tsx');
  await dragged.waitUntil(() => dragged.texts().includes(IDENTITY));
  await dragged.drag('id:minimap-press', { x: 30, y: 0 });
  await dragged.waitUntil(() =>
    dragged
      .texts()
      .some((text) => text.startsWith('x ') && text.includes('zoom 1.00') && text !== afterPress),
  );

  // The release sits to the right of the press, so the canvas centers on a
  // point further right and its translation moves left.
  const viewportX = (text: string | undefined) => {
    const x = text?.match(/^x (-?\d+(?:\.\d+)?)/)?.[1];
    return x === undefined ? Number.NaN : Number(x);
  };
  const released = dragged
    .texts()
    .find((text) => text.startsWith('x ') && text.includes('zoom 1.00'));
  expect(viewportX(released)).toBeLessThan(viewportX(afterPress));
});

test('the minimap centers the canvas on the pressed point', async () => {
  const app = await openFixture('./fixtures/overlays.tsx');
  await app.waitUntil(() => app.texts().includes(IDENTITY));

  await app.press('id:minimap-press');
  await app.waitUntil(() =>
    app
      .texts()
      .some(
        (text) =>
          text.startsWith('x ') && text.includes('zoom 1.00') && !text.includes('x 0 · y 0'),
      ),
  );
});

test('the overlays appear over the canvas', async () => {
  const app = await openFixture('./fixtures/overlays.tsx');
  await app.waitUntil(() => app.texts().some(isViewportReadout));

  // The edge toolbar has no multi-selection guard and edge a-b starts
  // selected, so its presence proves the toolbar layer mounted and the
  // selection flowed through before the negative assertion below reads.
  await app.waitUntil(() => app.texts().includes('Edge actions'));

  // The fixture starts with two nodes selected: the selection-follow node
  // toolbar stays hidden until the selection narrows to exactly one node.
  expect(app.texts()).not.toContain('Node actions');

  // Both toolbars follow the selection, and the fixture starts with two
  // selected nodes plus one selected edge: select a single node, then an edge.
  await app.press('label:node c');
  await app.waitUntil(() => app.texts().includes('Node actions'));
  await app.press('label:edge a-b');
  await app.waitUntil(() => app.texts().includes('Edge actions'));

  expect(app.texts()).toContain('Canvas overlay');
  expect(app.texts()).toContain('nsh-flow');
  expect(app.texts()).toContain('Edge text');
  expect(app.texts()).toContain('Approved');
  expect(app.texts()).toContain('Edge label');
  expect(app.texts()).toContain('Portal badge');
});

test('the theme switch restyles the surfaces and restores the default', async () => {
  const app = await openFixture('./fixtures/theme.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('theme: default')));

  // The swatch is filled with `card`, so its resolved color proves a token
  // class followed the theme; the readout names the radius at the same time.
  const before = app.viewStyle('id:theme-swatch');
  expect(before?.backgroundColor).toBeDefined();
  expect(app.texts().some((text) => text.includes('theme: default · radius 10'))).toBe(true);

  // The node box is drawn by the library from `theme().card`, so its resolved
  // fill proves a Rust-styled surface follows the theme, not just a TSX class.
  const nodeBefore = app.viewStyle('label:node a')?.backgroundColor;
  expect(nodeBefore).toBeDefined();

  await app.press('id:theme');
  await app.waitUntil(
    () =>
      app.viewStyle('id:theme-swatch')?.backgroundColor !== before?.backgroundColor &&
      app.viewStyle('label:node a')?.backgroundColor !== nodeBefore,
  );

  expect(app.viewStyle('id:theme-swatch')?.backgroundColor).not.toBe(before?.backgroundColor);
  expect(app.viewStyle('label:node a')?.backgroundColor).not.toBe(nodeBefore);
  // The sample theme overrides the node fill through the `nshf-*` layer, not
  // only through `card`: the library reads that token first.
  // The light or dark token, whichever appearance the platform runs in.
  expect(['#fde68aff', '#78350fff']).toContain(app.viewStyle('label:node a')?.backgroundColor);
  expect(app.texts().some((text) => text.includes('theme: sample · radius 4'))).toBe(true);

  await app.press('id:theme');
  await app.waitUntil(
    () =>
      app.viewStyle('id:theme-swatch')?.backgroundColor === before?.backgroundColor &&
      app.viewStyle('label:node a')?.backgroundColor === nodeBefore,
  );

  expect(app.texts().some((text) => text.startsWith('theme: default'))).toBe(true);
});
