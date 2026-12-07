import { expect, open, test } from 'nsh/test';
import { HEIGHT, WIDTH } from './tests/gallery';

test('the standalone uncontrolled canvas draws the props and reports its viewport', async () => {
  const app = await open('./UncontrolledApp.tsx', { width: WIDTH, height: HEIGHT });
  await app.waitUntil(() => app.texts().includes('Free A'));
  await app.waitUntil(() => app.texts().includes('Free B'));
  await app.waitUntil(() => app.texts().includes('Free edge'));
  await app.waitUntil(() => app.texts().some((text) => text.includes('x 0 · y 0 · zoom 1.00')));

  expect(app.texts().some((text) => text.includes('2 nodes · 1 edge'))).toBe(true);

  await app.press('id:uncontrolled-pan');
  await app.waitUntil(() => app.texts().some((text) => text.includes('x 40 · y 20 · zoom 1.00')));

  await app.press('id:uncontrolled-zoom');
  await app.waitUntil(() => app.texts().some((text) => text.includes('zoom 1.20')));

  await app.press('id:uncontrolled-reset');
  await app.waitUntil(() => app.texts().some((text) => text.includes('x 0 · y 0 · zoom 1.00')));

  // The empty canvas middle is away from both nodes, so this is a pan.
  await app.drag('id:flow', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('x 40 · y 20 · zoom 1.00')));
});
