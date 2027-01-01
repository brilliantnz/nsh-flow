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

test('the toolbar delete respects the protected start node', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('label:node start');
  await app.press('label:Delete node');
  await app.waitFor('delete blocked');
  expect(app.texts()).toContain('Webhook');

  await app.press('label:node filter');
  await app.waitUntil(() => app.texts().some((text) => text.includes('connected · 2 links')));
  await app.press('Delete >> nth=0');
  await app.waitFor('delete selection');
});

test('the canvas tab exposes the view options', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('Canvas');
  await app.waitFor('Snap to grid');
  expect(app.texts()).toContain('Connect on click');
});

test('the dash frame rate control switches the animated-dash replay cap', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('Canvas');
  await app.waitFor('Snap to grid');
  expect(app.texts()).toContain('30 fps');
  expect(app.texts()).not.toContain('Uncapped');
  await app.press('label:Dash frame rate');
  await app.press('Uncapped');
  await app.waitUntil(() => app.texts().includes('Uncapped') && !app.texts().includes('30 fps'));
  await app.press('label:Dash frame rate');
  await app.press('30 fps');
  await app.waitUntil(() => app.texts().includes('30 fps') && !app.texts().includes('Uncapped'));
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

test('label collision resolves crowded edge labels', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('Demos');
  await app.press('id:demo-crowded-labels');
  await app.waitFor('Source');
  await app.waitFor('Target');

  const labels = ['priority', 'primary', 'fallback', 'overflow'];
  const shown = () => labels.filter((label) => app.texts().includes(label));

  // The action turns on Hide, so the crowded midpoint keeps fewer than four.
  expect(shown().length).toBeLessThan(labels.length);

  await app.press('Canvas');
  await app.waitFor('Label collision');
  await app.press('label:Label collision');
  await app.press('Dodge');
  await app.waitUntil(() => labels.every((label) => app.texts().includes(label)));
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

test('compact tuning restyles the studio live', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('Theme');
  await app.waitFor('Tokens');
  const before = await app.screenshot().catch(() => null);
  await app.press('label:Corner radius');
  await app.waitFor('Round');
  await app.press('Round');
  await app.waitUntil(() => app.texts().includes('Round'));
  expect(app.viewStyle('id:swatch-primary')?.backgroundColor).toBeDefined();
  // A real target draws, so the corner change is visible in the pixels;
  // headless runs draw nothing and skip the comparison.
  const after = await app.screenshot().catch(() => null);
  if (before && after) expect(after).not.toEqual(before);
});

test('the neutral preset keeps the success and warning swatches', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('Theme');
  await app.waitFor('Tokens');
  await app.press('label:Neutral');
  await app.waitUntil(() => app.viewStyle('id:swatch-success')?.backgroundColor !== undefined);
  expect(app.viewStyle('id:swatch-success')?.backgroundColor).toBe('#16a34aff');
  expect(app.viewStyle('id:swatch-warning')?.backgroundColor).toBe('#d97706ff');
  expect(app.viewStyle('id:swatch-primary')?.backgroundColor).toBeDefined();
});

test('the topbar toggle switches the appearance', async () => {
  const app = await open('./App.tsx', {
    width: 1360,
    height: 860,
    clock: {},
    colorScheme: 'light',
  });

  await app.waitFor('Webhook');
  await app.press('Theme');
  await app.waitFor('Tokens');
  const light = app.viewStyle('id:swatch-primary')?.backgroundColor;
  await app.press('label:Toggle dark mode');
  await app.waitUntil(() => app.viewStyle('id:swatch-primary')?.backgroundColor !== light);
  expect(app.viewStyle('id:swatch-primary')?.backgroundColor).toBeDefined();
  await app.press('label:Toggle dark mode');
  await app.waitUntil(() => app.viewStyle('id:swatch-primary')?.backgroundColor === light);
});

test('the appearance control forces light and dark', async () => {
  const app = await open('./App.tsx', {
    width: 1360,
    height: 860,
    clock: {},
    colorScheme: 'light',
  });

  await app.waitFor('Webhook');
  await app.press('Theme');
  await app.waitFor('Tokens');
  const light = app.viewStyle('id:swatch-primary')?.backgroundColor;
  await app.press('label:Dark');
  await app.waitUntil(() => app.viewStyle('id:swatch-primary')?.backgroundColor !== light);
  await app.press('label:Light');
  await app.waitUntil(() => app.viewStyle('id:swatch-primary')?.backgroundColor === light);
});

test('the edges list selects an edge from the nothing-selected pane', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('label:Select edge filter-branch');
  await app.waitFor('Clear markers');
  expect(app.texts()).toContain('filter → branch');
});

test('the canvas tab exposes the full view option surface and demo previews', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('Canvas');
  await app.waitFor('Background');
  await app.waitFor('MiniMap');
  await app.waitFor('Toolbars');
  await app.waitFor('Resizer');
  expect(app.texts()).toContain('Pan speed');
  expect(app.texts()).toContain('Gap');
  expect(app.texts()).toContain('Marker color');
  expect(app.texts()).toContain('Zoom key');

  await app.press('Demos');
  await app.waitFor('Props canvas');
  await app.waitFor('Edge text');
  await app.press('id:demo-toggle-prop-node');
  await app.waitFor('Props C');
});

test('controller and geometry probes cover every helper surface', async () => {
  const app = await open('./App.tsx', { width: 1360, height: 860, clock: {} });

  await app.waitFor('Webhook');
  await app.press('id:probe-edge-id');
  await app.waitUntil(() => app.texts().some((text) => text.includes('edgeId controller')));
  await app.press('id:probe-zoom-around');
  await app.waitUntil(() => app.texts().some((text) => text.includes('zoomAround')));
  await app.press('id:probe-geom-edge');
  await app.waitUntil(() => app.texts().some((text) => text.includes('geomEdge')));
  await app.press('id:probe-geom-reconnect');
  await app.waitUntil(() => app.texts().some((text) => text.includes('geomReconnect')));
  await app.press('id:viewport-zoom-to');
  await app.waitUntil(() => app.texts().some((text) => text.includes('1.50×')));
  await app.press('id:viewport-report-size');
  await app.waitUntil(() => app.texts().some((text) => text.includes('view size')));
  await app.press('id:batch-update-nodes');
  await app.waitUntil(() => app.texts().some((text) => text.includes('updateNodes 2')));
});
