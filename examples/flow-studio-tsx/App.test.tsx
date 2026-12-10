// Flow Studio's product flows, with the steps a user takes.
import { expect, open, test } from 'nsh/test';

test('the studio opens with its regions and the seeded graph', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Flow Studio');
  expect(app.texts()).toContain('Nodes');
  expect(app.texts()).toContain('Inspector');
  expect(app.texts()).toContain('Wiretap');
  await app.waitFor('Webhook');
  await app.waitFor('Route by team');
});

test('a palette press adds a node and selects it', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('label:Add Branch node');
  await app.waitUntil(() => app.texts().some((text) => text.includes('branch-20 · branch')));
});

test('dragging a palette kind onto the canvas places it at the drop point', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.drag('id:palette-branch', { x: 220, y: -20 }, { hold: 300 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('branch-20 · branch')));
});

test('the wiretap records app and canvas events', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('label:Add Filter node');
  await app.waitFor('add node');
});

test('stepping the run marks one node and stops cleanly', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('label:Step simulation');
  await app.waitFor('run start');
  expect(app.texts().some((text) => text.includes('1/'))).toBe(true);
  await app.press('label:Stop simulation');
  await app.waitFor('run stop');
});

test('the canvas tab exposes the view options', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('Canvas');
  await app.waitFor('Snap to grid');
  expect(app.texts()).toContain('Connect on click');
});

test('a theme preset restyles the swatches', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('Theme');
  await app.waitFor('Tokens');
  const before = app.viewStyle('id:swatch-primary')?.backgroundColor;
  await app.press('label:Blueprint');
  await app.waitUntil(() => app.viewStyle('id:swatch-primary')?.backgroundColor !== before);
  expect(app.viewStyle('id:swatch-primary')?.backgroundColor).not.toBe(before);
});

test('the inspector follows a controller selection', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('Demos');
  await app.press('id:demo-inspect-group');
  await app.waitFor('group-1 · group');
});

test('dropping a connection on empty canvas adds and connects a node', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.drag('label:handle filter source out', { x: 100, y: 150 });
  await app.waitUntil(() => app.texts().some((text) => text.includes('action-20 · action')));
  expect(app.texts().some((text) => text.includes('auto node'))).toBe(true);
});

test('pressing a seeded node selects it and fills the inspector', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('label:node branch');
  await app.waitFor('branch · branch');
});

test('the studio theme is the one applied at launch', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('Theme');
  const atLaunch = app.viewStyle('id:swatch-primary')?.backgroundColor;
  await app.press('label:Studio');
  const afterStudio = app.viewStyle('id:swatch-primary')?.backgroundColor;
  expect(atLaunch).toBe(afterStudio);
  expect(atLaunch).toBeDefined();
});

test('an icon button shows its tooltip on hover', async () => {
  const app = await open('./App.tsx', {
    width: 1360,
    height: 860,
    platform: 'macos',
    clock: {},
  });

  await app.waitFor('Webhook');
  await app.hover('label:Run simulation');
  await app.waitFor('Run simulation');
});

test('the demos tab adds a subflow group', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('Demos');
  await app.press('id:demo-subflow');
  await app.waitFor('New group');
  expect(app.texts()).toContain('Inside');
});

test('reversing a normal edge swaps its endpoints', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('label:edge filter-branch');
  await app.waitFor('filter → branch');
  await app.press('Reverse');
  await app.waitFor('branch → filter');
  await app.waitFor('reverse edge');
});

test('reversing a trigger edge is unavailable in strict mode', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('label:edge start-filter');
  await app.waitFor('start → filter');
  await app.press('Reverse');
  await app.waitFor('reverse edge unavailable');
  expect(app.texts()).toContain('start → filter');
  expect(app.texts()).not.toContain('filter → start');
});

test('the edges list selects an edge from the nothing-selected pane', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('label:Select edge filter-branch');
  await app.waitFor('Clear markers');
  expect(app.texts()).toContain('filter → branch');
});
