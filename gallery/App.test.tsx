import { expect, open, test } from 'nsh/test';
function isViewportReadout(text: string): boolean {
  return text.startsWith('x ') && text.includes(' · y ') && text.includes(' · zoom ');
}

test('the gallery shows its nodes, overlay, and viewport readout', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });

  // The signals are seeded from the controller's authored nodes.
  expect(app.texts()).toContain('Intake');
  expect(app.texts()).toContain('Review');
  expect(app.texts()).toContain('Publish');
  expect(app.texts()).toContain('Archive');
  expect(app.texts()).toContain('Canvas overlay');
  expect(app.texts().some(isViewportReadout)).toBe(true);
});

test('the zoom buttons anchor the reported view center', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });

  // A fresh flow fits its nodes first; reset to a known identity viewport.
  await app.press('reset-view');
  await app.waitUntil(() => app.texts().includes('x 0 · y 0 · zoom 1.00'));

  // The controller zooms around the center of the 1200 × 700 view it was
  // told about: v' = c - (c - v) * (z' / z), with c = (600, 350). The step
  // is 1.2, so zoom out divides the identity zoom by 1.2 and zoom in
  // multiplies it.
  await app.press('zoom-out');
  await app.waitUntil(() => app.texts().includes('x 100 · y 58 · zoom 0.83'));

  await app.press('reset-view');
  await app.waitUntil(() => app.texts().includes('x 0 · y 0 · zoom 1.00'));

  await app.press('zoom-in');
  await app.waitUntil(() => app.texts().includes('x -120 · y -70 · zoom 1.20'));
});

test('the fit button frames the demo nodes', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });

  await app.press('reset-view');
  await app.waitUntil(() => app.texts().includes('x 0 · y 0 · zoom 1.00'));

  // The four 150 × 56 nodes span (60, 80) to (710, 456); fitting them into
  // 1200 × 700 with 5% padding per side gives zoom 1.6615 around (385, 268).
  await app.press('fit-view');
  await app.waitUntil(() => app.texts().includes('x -40 · y -95 · zoom 1.66'));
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
