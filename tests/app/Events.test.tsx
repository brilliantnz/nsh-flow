import { expect, test } from 'nsh/test';
import { openFixture } from './tests/harness';

test('the events page logs pan, pane, pointer and node drag events', async () => {
  // A desktop platform: the wheel step at the end needs a mouse.
  const app = await openFixture('./fixtures/events.tsx', { platform: 'macos' });
  await app.waitUntil(() => app.texts().some((text) => text.includes('init 1.00')));

  // a and b start selected, so dragging a is a multi-node selection drag.
  await app.drag('label:node a', { x: 20, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('selection drag start 2')));
  await app.waitUntil(() => app.texts().some((text) => text.includes('selection drag stop 2')));

  // Node d does not drag, so the gesture pans the canvas.
  await app.drag('label:node d', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('move start')));
  await app.waitUntil(() => app.texts().some((text) => text.includes('move end')));
  await app.waitUntil(() => app.texts().some((text) => text.includes('viewport x ')));

  await app.press('id:flow', { position: { x: 810, y: 480 } });
  await app.waitUntil(() => app.texts().some((text) => text.includes('pane press')));

  await app.drag('label:node c', { x: 20, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('node drag start c')));
  await app.waitUntil(() => app.texts().some((text) => text.includes('node drag stop c')));
  await app.waitUntil(() => app.texts().some((text) => text.includes('selection change')));

  // The wheel zooms around the pointer (one 16-point notch, about 1.02 on
  // the two-decimal readout) and reports the pane scroll with DOM's sign: a
  // negative y is a scroll up.
  await app.wheel('id:flow', { y: -16 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('scroll -16')));
  await app.waitUntil(() => app.texts().some((text) => text.includes('zoom 1.02')));
}, 60_000);

test('the events page logs a selection box on the empty canvas', async () => {
  // A wider window keeps the canvas middle clear of the initial nodes.
  const app = await openFixture('./fixtures/events.tsx', { width: 1400 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('init 1.00')));

  await app.drag('id:flow', { x: -300, y: 100 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('selection start')));
  await app.waitUntil(() => app.texts().some((text) => text.includes('selection end')));
}, 60_000);

test('the events page selects a node a default marquee only clips', async () => {
  // The fixture passes no selectionMode, so the default applies. From the
  // canvas middle a drag up-left draws a box that clips node c (560,100,
  // 150x56) without containing it: under the default it selects c alone.
  const app = await openFixture('./fixtures/events.tsx', { width: 1400 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('init 1.00')));

  await app.drag('id:flow', { x: -160, y: -300 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('selection change 1/0')));
  await app.waitUntil(() => app.texts().some((text) => text.includes('selection end')));
}, 60_000);

test('the events page logs an edge click on the painted path', async () => {
  const app = await openFixture('./fixtures/events.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.includes('init 1.00')));

  // The b-c route runs from b's out handle (450, 228) to c's in handle
  // (560, 128); this quarter point is clear of both nodes and the edge's
  // 2-point focus stop at its middle.
  await app.press('id:flow', { position: { x: 478, y: 203 } });
  await app.waitUntil(() => app.texts().some((text) => text.includes('edge click b-c')));
}, 60_000);

test('the events page logs a node context menu on a desktop', async () => {
  const app = await openFixture('./fixtures/events.tsx', { platform: 'macos' });
  await app.waitUntil(() => app.texts().some((text) => text.includes('init 1.00')));

  await app.rightClick('label:node b');
  await app.waitUntil(() => app.texts().some((text) => text.includes('node context b')));
  // The same press also resolves the selected set's context menu.
  await app.waitUntil(() => app.texts().some((text) => text.includes('selection context 2')));

  // The middle and forward buttons are mouse-up/aux presses: the aux target
  // hears both with the button it was pressed with.
  await app.press('id:aux-target', { button: 'middle' });
  await app.waitUntil(() => app.texts().includes('aux middle'));
  await app.press('id:aux-target', { button: 'forward' });
  await app.waitUntil(() => app.texts().includes('aux forward'));

  // Pressing the canvas with those buttons reports aux clicks through
  // onAuxClick: the node under the pointer, with flow coordinates. No
  // primary click, press pair or selection change follows.
  const log = () => app.texts().find((text) => text.startsWith('event ')) ?? '';
  await app.press('label:node c', { button: 'middle' });
  await app.waitUntil(() => app.texts().some((text) => text.includes('aux middle node:c 635,128')));
  await app.press('label:node c', { button: 'forward' });
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('aux forward node:c 635,128')),
  );
  expect(log()).not.toContain('node click');
  expect(log()).not.toContain('pane press');
  expect(app.accessibility('label:node c')?.selected).toBe(false);

  // The primary button is unchanged: it still clicks and selects.
  await app.press('label:node c');
  await app.waitUntil(() => app.texts().some((text) => text.includes('node click c')));
  expect(app.accessibility('label:node c')?.selected).toBe(true);
}, 60_000);

test('the events page reports aux clicks on the pane, a node and an edge', async () => {
  const app = await openFixture('./fixtures/events.tsx', { platform: 'macos' });
  await app.waitUntil(() => app.texts().some((text) => text.includes('init 1.00')));

  // The empty pane: the identity viewport makes the flow point the press
  // point.
  await app.press('id:flow', { position: { x: 810, y: 480 }, button: 'middle' });
  await app.waitUntil(() => app.texts().some((text) => text.includes('aux middle pane 810,480')));

  // Node c's center: its box (560, 100) plus half its 150x56 size.
  await app.press('label:node c', { button: 'middle' });
  await app.waitUntil(() => app.texts().some((text) => text.includes('aux middle node:c 635,128')));

  // The b-c straight route's quarter point, clear of both nodes, as the
  // edge click test uses it; the forward button must report the same target.
  await app.press('id:flow', { position: { x: 478, y: 203 }, button: 'forward' });
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('aux forward edge:b-c 478,203')),
  );
}, 60_000);

test('the events page logs click-connect and reconnect lifecycles', async () => {
  const app = await openFixture('./fixtures/events.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.includes('init 1.00')));

  // Node a's resize line hugs the right border the dot sits on, so press
  // the dot's inner half, clear of the line control.
  await app.press('label:handle a source out', { position: { x: -4, y: 3 } });
  await app.press('label:handle d target in');
  await app.waitUntil(() => app.texts().some((text) => text.includes('click connect start a:out')));
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('click connect end a:out → d:in')),
  );

  // The selected a-b edge exposes its reconnect endpoints.
  await app.drag('label:reconnect a-b target in', { x: 260, y: -100 });
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('reconnect start a-b target')),
  );
  await app.waitUntil(() => app.texts().some((text) => text.includes('reconnect end a-b')));
}, 60_000);

test('the events page logs the resize lifecycle from its own resizer', async () => {
  const app = await openFixture('./fixtures/events.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.includes('init 1.00')));

  await app.drag('id:resize-a-handle-bottom-right', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('resize start a')));
  await app.waitUntil(() => app.texts().some((text) => text.includes('resize end a')));

  expect(app.texts().some((text) => text.includes('resize start a'))).toBe(true);
}, 60_000);
