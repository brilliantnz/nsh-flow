import { expect, test } from 'nsh/test';
import { openFixture } from './tests/harness';

test('the panels page cycles both toolbars and the controls zoom', async () => {
  const app = await openFixture('./fixtures/panels.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.includes('node toolbar: top center')));
  expect(app.texts()).toContain('Group toolbar a,b');

  await app.press('id:panel-node-position');
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('node toolbar: right center')),
  );

  await app.press('id:panel-node-align');
  await app.waitUntil(() => app.texts().some((text) => text.includes('node toolbar: right end')));

  // The horizontal controls are the canvas's own, so their zoom is reported
  // by the shared viewport readout.
  await app.press('label:Zoom in');
  await app.waitUntil(() => app.texts().some((text) => text.includes('zoom 1.20')));
});

test('the node toolbar moves to the pressed side and alignment', async () => {
  const app = await openFixture('./fixtures/panels.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.includes('node toolbar: top center')));

  const node = app.layout('label:node a');
  const top = app.layout('text:node: top center');
  expect(node).not.toBeNull();
  expect(top).not.toBeNull();

  // On top the toolbar sits above the node, inside its horizontal span.
  expect(top?.y).toBeLessThan(node?.y ?? 0);
  expect(top?.x).toBeGreaterThanOrEqual(node?.x ?? 0);
  expect((top?.x ?? 0) + (top?.width ?? 0)).toBeLessThanOrEqual(
    (node?.x ?? 0) + (node?.width ?? 0),
  );

  await app.press('id:panel-node-position');
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('node toolbar: right center')),
  );

  const right = app.layout('text:node: right center');
  expect(right).not.toBeNull();

  // On the right the toolbar starts past the node's right edge, centered on
  // its height.
  expect(right?.x).toBeGreaterThanOrEqual((node?.x ?? 0) + (node?.width ?? 0));
  const nodeCenter = (node?.y ?? 0) + (node?.height ?? 0) / 2;
  const rightCenter = (right?.y ?? 0) + (right?.height ?? 0) / 2;
  expect(Math.abs(rightCenter - nodeCenter)).toBeLessThanOrEqual(1);

  await app.press('id:panel-node-align');
  await app.waitUntil(() => app.texts().some((text) => text.includes('node toolbar: right end')));

  const end = app.layout('text:node: right end');
  expect(end).not.toBeNull();

  // Aligned to the end, the toolbar drops to the node's bottom half.
  expect(end?.y).toBeGreaterThan(right?.y ?? 0);
  expect(end?.y).toBeGreaterThan(nodeCenter);
});

test('the minimap reports its press and extra options', async () => {
  const app = await openFixture('./fixtures/overlays.tsx');
  await app.waitUntil(() => app.texts().includes('minimap press none'));

  // The picture's center sits over node b, so the press reports it and the
  // same press centers the canvas on that flow point.
  await app.press('id:minimap-press');
  await app.waitUntil(() =>
    app.texts().some((text) => text.startsWith('minimap press ') && text !== 'minimap press none'),
  );

  await app.press('id:overlay-minimap-edges');
  await app.waitUntil(() => app.texts().some((text) => text.includes('minimap edges on')));

  await app.press('id:overlay-minimap-inverse');
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('minimap edges on') && text.includes('inverse on')),
  );
});

test('the handles page connects a variant source and target', async () => {
  const app = await openFixture('./fixtures/handles.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a source:')));

  // Node a's right handle sits at (210, 108); node b's target at (300, 228).
  // The target cannot start a click connection, so the gesture is a drag.
  await app.drag('label:handle a source h-right', { x: 90, y: 120 });
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('connection: a:h-right → b:h-target')),
  );

  expect(app.texts().some((text) => text.includes('start: a:h-right source'))).toBe(true);
});

test('a resize control handle and a line resize their nodes', async () => {
  const app = await openFixture('./fixtures/resize-controls.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a 150x56')));

  // The top-left control moves the origin, so its minimum height clamps the
  // 36-point result to 40.
  await app.drag('id:resize-b-handle-top-left', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('b 110x40')));

  // The right line resizes on the horizontal axis only.
  await app.drag('id:resize-d-line-right', { x: 40, y: 0 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('d 190x56')));
});

test('the resize control guard vetoes a commit', async () => {
  const app = await openFixture('./fixtures/resize-controls.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a 150x56')));

  await app.press('id:control-guard');
  await app.waitUntil(() => app.texts().some((text) => text.includes('guard: reject')));

  await app.drag('id:resize-b-handle-bottom-right', { x: 40, y: 0 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('end b 150x56')));

  expect(app.texts()).toContain('a 150x56 · b 150x56 · c 150x56 · d 150x56');
});

test('the registries page draws the custom node and edge renderers', async () => {
  const app = await openFixture('./fixtures/registries.tsx');
  await app.press('id:registry-add-node');
  await app.waitUntil(() => app.texts().includes('Gallery node'));

  await app.press('id:registry-add-edge');
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('Gallery edge gallery-edge-demo')),
  );

  expect(app.texts().some((text) => text.includes('custom nodes: g1'))).toBe(true);
  expect(app.texts().some((text) => text.includes('custom edges: gallery-edge-demo'))).toBe(true);
});

test('the controls call back and the custom button presses', async () => {
  const app = await openFixture('./fixtures/panels.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.includes('controls: none')));

  await app.press('label:Zoom in');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('controls: zoom 1.20')));

  await app.press('label:Custom');
  await app.waitUntil(() => app.texts().some((text) => text.includes('custom: 1')));

  // Flipping the orientation re-styles the toolbar; the custom child button
  // placed inside it must survive both flips and stay pressable.
  await app.press('id:panel-controls-orientation');
  await app.waitUntil(() => app.texts().some((text) => text.includes('orientation: vertical')));

  await app.press('label:Custom');
  await app.waitUntil(() => app.texts().some((text) => text.includes('custom: 2')));

  await app.press('id:panel-controls-orientation');
  await app.waitUntil(() => app.texts().some((text) => text.includes('orientation: horizontal')));

  await app.press('label:Custom');
  await app.waitUntil(() => app.texts().some((text) => text.includes('custom: 3')));

  // Hiding the zoom buttons removes them from the tree entirely: no layout
  // box remains to press or focus.
  await app.press('id:panel-show-zoom');
  await app.waitUntil(() => app.texts().some((text) => text.includes('show zoom: false')));
  expect(app.layout('label:Zoom in')).toBeNull();

  await app.press('id:panel-show-zoom');
  await app.waitUntil(() => app.texts().some((text) => text.includes('show zoom: true')));
  expect(app.layout('label:Zoom in')).not.toBeNull();

  // One toggle: its label follows the canvas's input state.
  await app.press('label:Lock canvas');
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('controls: interactive false')),
  );
  // The toggle is one button whose accessible name switched.
  await app.press('label:Unlock canvas');
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('controls: interactive true')),
  );
});

test('the z-index page cycles the paint mode and adds the built-in kinds', async () => {
  const app = await openFixture('./fixtures/z-index.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('mode basic')));

  await app.press('id:zindex-cycle');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('mode auto')));

  await app.press('id:zindex-cycle');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('mode manual')));

  await app.press('id:kind-add');
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('kinds: input, output, group')),
  );
  await app.waitUntil(() => app.texts().includes('Input node'));
  await app.waitUntil(() => app.texts().includes('Group node'));
});

test('the sub-flows page places a child inside its group', async () => {
  const app = await openFixture('./fixtures/subflows.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('subflow:')));

  await app.press('id:subflow-add');
  await app.waitUntil(() => app.texts().some((text) => text.includes('child box 650,350 160x56')));
});

test('the edge options page cycles the line kind and toggles a flag', async () => {
  const app = await openFixture('./fixtures/edge-options.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('line bezier')));

  await app.press('id:option-add-edge');
  await app.waitUntil(() => app.texts().some((text) => text.includes('edge option-edge')));

  await app.press('id:option-line');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('line straight')));

  await app.press('id:option-selectable');
  await app.waitUntil(() => app.texts().some((text) => text.includes('selectable off')));

  await app.press('id:option-mode');
  await app.waitUntil(() => app.texts().some((text) => text.includes('mode loose')));
});

test('the flags page hides a demo node and toggles its edge animation', async () => {
  const app = await openFixture('./fixtures/flags.tsx');
  await app.press('id:flag-add');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('node flag-node')));
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('edge flag-edge')));
  expect(app.texts()).toContain('Flag node');

  await app.press('id:flag-node-hidden');
  await app.waitUntil(() => app.texts().some((text) => text.includes('hidden on')));
  await app.waitUntil(() => !app.texts().includes('Flag node'));

  await app.press('id:flag-edge-animated');
  await app.waitUntil(() =>
    app.texts().some((text) => text.startsWith('edge flag-edge') && text.includes('animated off')),
  );
});

const INITIAL_POSITIONS = 'a 60,80* · b 300,200* · c 560,100 · d 300,300';

test('the viewport options page cycles the live view props', async () => {
  // A wheel needs a desktop platform: a phone has none, so the steps would
  // be dropped without moving the canvas.
  const app = await openFixture('./fixtures/viewport-options.tsx', { platform: 'macos' });
  await app.waitUntil(() => app.texts().some((text) => text.includes('panOnScroll off')));
  await app.waitUntil(() => app.texts().includes(INITIAL_POSITIONS));

  const viewport = () => app.texts().find((text) => text.startsWith('x ')) ?? '';

  await app.press('id:vp-pan-scroll');
  await app.waitUntil(() => app.texts().some((text) => text.includes('panOnScroll on')));

  // With panOnScroll on the wheel pans instead of zooming: the viewport moves
  // against the delta (positive y scrolls the content up) and the zoom stays.
  await app.wheel('id:flow', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().includes('x -40 · y -20 · zoom 1.00'));

  // The pan mode filters the wheel to one axis.
  await app.press('id:vp-pan-mode');
  await app.waitUntil(() => app.texts().some((text) => text.includes('mode vertical')));
  await app.wheel('id:flow', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().includes('x -40 · y -40 · zoom 1.00'));

  await app.press('id:vp-pan-mode');
  await app.waitUntil(() => app.texts().some((text) => text.includes('mode horizontal')));
  await app.wheel('id:flow', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().includes('x -80 · y -40 · zoom 1.00'));

  // A Control-wheel is a trackpad pinch: it zooms even while panOnScroll
  // pans. Control scales the notch by ten on every platform, so the rounded
  // readout rises to about 1.25.
  await app.keyboard.down('ctrl');
  await app.wheel('id:flow', { y: -16 });
  await app.keyboard.up('ctrl');
  await app.waitUntil(() => viewport().includes('zoom 1.25'));

  // Without panOnScroll, zoomOnScroll still zooms: the pinch zoom times one
  // plain notch, about 1.28 on the two-decimal readout.
  await app.press('id:vp-pan-scroll');
  await app.waitUntil(() => app.texts().some((text) => text.includes('panOnScroll off')));
  await app.wheel('id:flow', { y: -16 });
  await app.waitUntil(() => viewport().includes('zoom 1.28'));

  // With both off the wheel moves nothing: the settled viewport stays put.
  await app.press('id:vp-zoom-scroll');
  await app.waitUntil(() => app.texts().some((text) => text.includes('zoomOnScroll off')));
  const settled = viewport();
  await app.wheel('id:flow', { y: -16 });
  expect(viewport()).toBe(settled);

  await app.press('id:vp-translate-extent');
  await app.waitUntil(() => app.texts().some((text) => text.includes('translateExtent 600x300')));

  await app.press('id:vp-animate');
  await app.waitUntil(() => app.texts().some((text) => text.includes('animateViewport off')));

  await app.press('id:vp-min-zoom');
  await app.waitUntil(() => app.texts().some((text) => text.includes('minZoom 0.75')));
}, 60_000);

test('interactive false stops a node press from selecting it', async () => {
  const app = await openFixture('./fixtures/viewport-options.tsx', { clock: {} });
  await app.waitUntil(() => app.texts().includes(INITIAL_POSITIONS));

  await app.press('id:vp-interactive');
  await app.waitUntil(() => app.texts().some((text) => text.includes('interactive off')));

  // Pause the manual clock so the press cannot move time, then step exactly
  // the 100ms the old sleep waited: `runFor` runs frames and timers as they
  // come due, so a selection landing in that window would show before the
  // assertions. The absence is proven at a known +100ms.
  app.clock?.pause();
  await app.press('label:node c');
  await app.clock?.runFor(100);

  expect(app.accessibility('label:node c')?.selected).toBe(false);
  expect(app.texts()).toContain(INITIAL_POSITIONS);
});

test('nodesDraggable false stops a node drag', async () => {
  const app = await openFixture('./fixtures/interaction.tsx');
  await app.waitUntil(() => app.texts().includes(INITIAL_POSITIONS));

  await app.press('id:int-nodes-draggable');
  await app.waitUntil(() => app.texts().some((text) => text.includes('nodesDraggable off')));

  await app.drag('label:node c', { x: 40, y: 20 });
  expect(app.texts()).toContain(INITIAL_POSITIONS);
});

test('elementsSelectable false stops a node press from selecting it', async () => {
  const app = await openFixture('./fixtures/interaction.tsx', { clock: {} });
  await app.waitUntil(() => app.texts().includes(INITIAL_POSITIONS));

  await app.press('id:int-elements-selectable');
  await app.waitUntil(() => app.texts().some((text) => text.includes('elementsSelectable off')));

  // Pause the manual clock so the press cannot move time, then step exactly
  // the 100ms the old sleep waited: `runFor` runs frames and timers as they
  // come due, so a selection landing in that window would show before the
  // assertions. The absence is proven at a known +100ms.
  app.clock?.pause();
  await app.press('label:node c');
  await app.clock?.runFor(100);

  expect(app.accessibility('label:node c')?.selected).toBe(false);
  expect(app.texts()).toContain(INITIAL_POSITIONS);
});

test('the delete key control reports its value', async () => {
  const app = await openFixture('./fixtures/interaction.tsx');
  await app.waitUntil(() => app.texts().includes(INITIAL_POSITIONS));

  // The mounted canvas registers its delete shortcut once at mount, so this
  // control demonstrates the value the prop carries rather than re-binding
  // the live shortcut (which would need a remount).
  await app.press('id:int-delete-key');
  await app.waitUntil(() => app.texts().some((text) => text.includes('deleteKey Delete')));

  await app.press('id:int-delete-key');
  await app.waitUntil(() => app.texts().some((text) => text.includes('deleteKey off')));

  await app.press('id:int-delete-key');
  await app.waitUntil(() => app.texts().some((text) => text.includes('deleteKey Backspace')));
});

test('the controller page reports queries and representative mutations', async () => {
  const app = await openFixture('./fixtures/instance.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.includes('ready')));

  await app.press('id:int-get-nodes');
  await app.waitUntil(() => app.texts().some((text) => text.includes('nodes a,b,c,d,e,f')));

  await app.press('id:int-nodes-bounds');
  await app.waitUntil(() => app.texts().some((text) => text.includes('bounds 40,80 670x276')));

  await app.press('id:int-edge-id');
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('edge id nshf-edge__a[out]->b[in]')),
  );

  await app.press('id:int-snapshot');
  await app.waitUntil(() => app.texts().some((text) => text.includes('snapshot 6 nodes 5 edges')));

  await app.press('id:int-zoom-to');
  await app.waitUntil(() => app.texts().some((text) => text.includes('zoom 1.20')));

  await app.press('id:int-update-node-data');
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('data a {"label":"Intake","phase":"updated"}')),
  );

  await app.press('id:int-get-node');
  await app.waitUntil(() => app.texts().some((text) => text.includes('node c at 560,100')));
}, 60_000);

test('the uncontrolled page drives the canvas from its props', async () => {
  const app = await openFixture('./fixtures/uncontrolled-page.tsx');
  await app.waitUntil(() => app.texts().includes('Free A'));
  await app.waitUntil(() => app.texts().includes('Free B'));
  await app.waitUntil(() => app.texts().includes('Free edge'));
  await app.waitUntil(() => app.texts().some((text) => text.includes('x 0 · y 0 · zoom 1.00')));

  await app.press('id:uncontrolled-pan');
  await app.waitUntil(() => app.texts().some((text) => text.includes('x 40 · y 20 · zoom 1.00')));

  await app.press('id:uncontrolled-zoom');
  await app.waitUntil(() => app.texts().some((text) => text.includes('zoom 1.20')));

  await app.press('id:uncontrolled-reset');
  await app.waitUntil(() => app.texts().some((text) => text.includes('x 0 · y 0 · zoom 1.00')));

  // The canvas still reports its movement through onViewportChange, which
  // writes the local viewport signal this page reads. Node f does not drag,
  // so the gesture pans the canvas.
  await app.drag('label:node f', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('x 40 · y 20 · zoom 1.00')));
}, 60_000);
