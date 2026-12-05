import { expect, open, test } from 'nsh/test';

function isViewportReadout(text: string): boolean {
  return text.startsWith('x ') && text.includes(' · y ') && text.includes(' · zoom ');
}

test('the gallery shows its nodes, overlay, and viewport readout', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });

  expect(app.texts()).toContain('Intake');
  expect(app.texts()).toContain('Review');
  expect(app.texts()).toContain('Publish');
  expect(app.texts()).toContain('Archive');
  expect(app.texts()).toContain('Canvas overlay');
  expect(app.texts().some(isViewportReadout)).toBe(true);
});

test('the zoom buttons keep the focus point fixed', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });

  // A fresh flow fits its nodes first; reset to a known identity viewport.
  await app.press('reset-view');
  await app.waitUntil(() => app.texts().includes('x 0 · y 0 · zoom 1.00'));

  // The zoom buttons use v' = p - (p - v) * (z' / z) around the center of
  // the first node's fallback box, (135, 108).
  await app.press('zoom-out');
  await app.waitUntil(() => app.texts().includes('x 68 · y 54 · zoom 0.50'));

  await app.press('reset-view');
  await app.waitUntil(() => app.texts().includes('x 0 · y 0 · zoom 1.00'));

  await app.press('zoom-in');
  await app.waitUntil(() => app.texts().includes('x -135 · y -108 · zoom 2.00'));
});

test('the pan button and a node drag both move the shared viewport', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });

  await app.press('reset-view');
  await app.waitUntil(() => app.texts().includes('x 0 · y 0 · zoom 1.00'));

  await app.press('pan');
  await app.waitUntil(() => app.texts().includes('x 40 · y 20 · zoom 1.00'));

  await app.press('reset-view');
  await app.waitUntil(() => app.texts().includes('x 0 · y 0 · zoom 1.00'));

  // Dragging a node runs the native pan values; the gesture reports the
  // same viewport the layers moved to.
  await app.drag('label:node a', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().includes('x 40 · y 20 · zoom 1.00'));
});
