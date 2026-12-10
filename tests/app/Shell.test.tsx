import { expect, test } from 'nsh/test';
import { openFixture } from './tests/harness';

const IDENTITY = 'x 0 · y 0 · zoom 1.00';
const PANNED = 'x 40 · y 20 · zoom 1.00';
const EDGES = 'a-b a:out>b:in* · b-c b:out>c:in · b-d b:out>d:in';

test('the shell opens on the main fixture and switches pages', async () => {
  const app = await openFixture('./App.tsx');

  // Default page is the main fixture.
  await app.waitUntil(() => app.texts().includes(IDENTITY));
  expect(app.texts()).toContain('a 60,80* · b 300,200* · c 560,100 · d 300,300');

  await app.press('nav-edges');
  await app.waitUntil(() => app.texts().includes(EDGES));

  await app.press('nav-theme');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('theme: default')));

  await app.press('nav-viewport');
  await app.waitUntil(() => app.texts().includes(IDENTITY));
  expect(app.texts()).toContain('a 60,80* · b 300,200* · c 560,100 · d 300,300');
});

test('each menu keeps its own viewport across switches', async () => {
  const app = await openFixture('./App.tsx');
  await app.waitUntil(() => app.texts().includes(IDENTITY));

  // Pan the main canvas away from identity.
  await app.press('pan');
  await app.waitUntil(() => app.texts().includes(PANNED));

  // The edges page mounts its own controller at its own initial state:
  // its edge readout is untouched, and main's panned viewport is nowhere.
  await app.press('nav-edges');
  await app.waitUntil(() => app.texts().includes(EDGES));
  expect(app.texts().includes(PANNED)).toBe(false);

  // Back on the main page, its own viewport is preserved — not shared,
  // not reset to identity by the switch.
  await app.press('nav-viewport');
  await app.waitUntil(() => app.texts().includes(PANNED));
});
