import { expect, open, test } from 'nsh/test';

const INITIAL = 'a 60,80* · b 300,200* · c 560,100 · d 300,400';
const IDENTITY = 'x 0 · y 0 · zoom 1.00';

function isViewportReadout(text: string): boolean {
  return text.startsWith('x ') && text.includes(' · y ') && text.includes(' · zoom ');
}

test('the gallery shows its nodes, overlay, and readouts', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });

  expect(app.texts()).toContain('Intake');
  expect(app.texts()).toContain('Review');
  expect(app.texts()).toContain('Publish');
  expect(app.texts()).toContain('Archive');
  expect(app.texts()).toContain('Canvas overlay');
  expect(app.texts().some(isViewportReadout)).toBe(true);
  await app.waitUntil(() => app.texts().includes(INITIAL));
});

test('dragging a node moves it without panning the canvas', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });
  await app.waitUntil(() => app.texts().includes(INITIAL));
  await app.waitUntil(() => app.texts().includes(IDENTITY));

  // The node starts unselected, so the press selects it and drags only it.
  // At identity zoom the screen delta is the flow delta; 40/20 keeps both
  // coordinates on the 20-point snap grid.
  await app.drag('label:node c', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('c 600,120*')));

  expect(app.texts()).toContain('a 60,80 · b 300,200 · c 600,120* · d 300,400');
  expect(app.texts()).toContain(IDENTITY);
});

test('a tiny drag leaves the node and the selection in place', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });
  await app.waitUntil(() => app.texts().includes(INITIAL));

  // Below the platform's pan slop: press recognition never turns into a
  // drag, so nothing moves and the unselected node stays unselected.
  await app.drag('label:node c', { x: 0.5, y: 0.5 });
  await app.waitUntil(() => app.texts().includes(INITIAL));

  expect(app.texts()).toContain(IDENTITY);
});

test('a drag on the non-draggable node pans the canvas instead', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });
  await app.waitUntil(() => app.texts().includes(INITIAL));

  await app.drag('label:node d', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().includes('x 40 · y 20 · zoom 1.00'));

  expect(app.texts()).toContain(INITIAL);
});

test('dragging one selected node moves every selected node', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });
  await app.waitUntil(() => app.texts().includes(INITIAL));

  // a and b start selected; both move by the same 40/20 delta and keep
  // their relative offset.
  await app.drag('label:node a', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('a 100,100*')));

  expect(app.texts()).toContain('a 100,100* · b 340,220* · c 560,100 · d 300,400');
  expect(app.texts()).toContain(IDENTITY);
});

test('dragging an unselected node selects it and clears the others', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });
  await app.waitUntil(() => app.texts().includes(INITIAL));

  await app.drag('label:node c', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('c 600,120*')));

  // a and b lost their `*`, c gained it, and d stays unselected.
  expect(app.texts()).toContain('a 60,80 · b 300,200 · c 600,120* · d 300,400');
});

test('a committed drag snaps to the 20-point grid', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });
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
  const app = await open('./App.tsx', { width: 900, height: 600 });
  await app.waitUntil(() => app.texts().includes(INITIAL));

  // The extent is 760 × 360 and the node box 150 × 56, so it stops at
  // x 610 and y 304.
  await app.drag('label:node c', { x: 100, y: 300 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('c 610,304*')));

  expect(app.texts()).toContain('a 60,80 · b 300,200 · c 610,304* · d 300,400');
});

test('the zoom buttons change the reported zoom around the layout center', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });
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
  const app = await open('./App.tsx', { width: 900, height: 600 });
  await app.press('reset-view');
  await app.waitUntil(() => app.texts().includes(IDENTITY));

  await app.press('fit-view');
  await app.waitUntil(() =>
    app.texts().some((text) => isViewportReadout(text) && !text.includes('zoom 1.00')),
  );
});

test('the pan button moves the viewport', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });
  await app.press('reset-view');
  await app.waitUntil(() => app.texts().includes(IDENTITY));

  await app.press('pan');
  await app.waitUntil(() => app.texts().includes('x 40 · y 20 · zoom 1.00'));
});
