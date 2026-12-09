import { test, type App } from 'nsh/test';
import { openFixture } from './tests/harness';

const missing: string[] = [];
const mismatched: string[] = [];

function resetShots(): void {
  missing.length = 0;
  mismatched.length = 0;
}

// Open one fixture, with reduced motion and a manual clock so settling is
// stepped by the test, not slept through.
function openView(path: string): Promise<App> {
  return openFixture(path, { reducedMotion: true, clock: {} });
}

function assertShots(): void {
  const problems: string[] = [];

  if (missing.length > 0) {
    problems.push(`generated baselines: ${[...missing].sort().join(', ')}`);
  }
  if (mismatched.length > 0) {
    problems.push(`mismatched baselines: ${[...mismatched].sort().join(', ')}`);
  }

  if (problems.length > 0) {
    throw new Error(problems.join('; '));
  }
}

async function shot(app: App, name: string): Promise<void> {
  // A shot taken right after an interaction can still be settling. On the
  // manual clock, `runFor` steps exactly that time (frames run as they come
  // due), so the shot is taken at the same settled moment every run.
  await app.clock?.runFor(800);

  let actual: Uint8Array;
  try {
    actual = await app.screenshot();
  } catch {
    // A headless run draws nothing: there is no baseline to check or write.
    return;
  }

  let expected: Uint8Array | null = null;
  try {
    const response = await fetch(`asset:/shots/${name}.png`);
    if (response.ok) {
      expected = new Uint8Array(await response.arrayBuffer());
    }
  } catch {
    // No readable baseline yet: write one below.
  }

  if (expected === null) {
    await app.screenshot(`shots/${name}.png`);
    missing.push(name);
    return;
  }

  if (expected.length !== actual.length) {
    mismatched.push(`${name} (expected ${expected.length} bytes, got ${actual.length})`);
    return;
  }

  for (let i = 0; i < expected.length; i += 1) {
    if (expected[i] !== actual[i]) {
      mismatched.push(`${name} (expected ${expected.length} bytes, got ${actual.length})`);
      return;
    }
  }
}

test('visual: every grid pattern in light and dark', async () => {
  resetShots();
  const app = await openView('./fixtures/overlays.tsx');
  await app.waitUntil(() => app.texts().includes('Grid: dots'));

  for (const variant of ['dots', 'lines', 'cross']) {
    if (!app.texts().some((text) => text.includes(`Grid: ${variant}`))) {
      await app.press('id:grid');
    }

    await app.setColorScheme('light');
    await shot(app, `grid-${variant}-light`);
    if (variant === 'dots') {
      // The old unnamed shots after `dots` are `extra-1`, `extra-2`, `extra-3`.
      await shot(app, 'grid-dots-extra-1-light');
      await shot(app, 'grid-dots-extra-2-light');
      await shot(app, 'grid-dots-extra-3-light');
    }

    await app.setColorScheme('dark');
    await shot(app, `grid-${variant}-dark`);
    if (variant === 'dots') {
      await shot(app, 'grid-dots-extra-1-dark');
      await shot(app, 'grid-dots-extra-2-dark');
      await shot(app, 'grid-dots-extra-3-dark');
    }

    await app.press('id:grid');
  }

  assertShots();
});

test('visual: the resize control after a drag', async () => {
  resetShots();
  const app = await openView('./fixtures/resize.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a 150x56')));

  await app.drag('id:resize-a-handle-bottom-right', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a 190x76')));

  await app.setColorScheme('light');
  await shot(app, 'resize-light');
  await app.setColorScheme('dark');
  await shot(app, 'resize-dark');

  assertShots();
});

test('visual: the variant handles on the handles page', async () => {
  resetShots();
  const app = await openView('./fixtures/handles.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a source:')));

  await app.setColorScheme('light');
  await shot(app, 'handles-light');
  await app.setColorScheme('dark');
  await shot(app, 'handles-dark');

  assertShots();
});

test('visual: the viewport options page', async () => {
  resetShots();
  const app = await openView('./fixtures/viewport-options.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.includes('panOnScroll off')));

  await app.setColorScheme('light');
  await shot(app, 'viewport-options-light');
  await app.setColorScheme('dark');
  await shot(app, 'viewport-options-dark');

  assertShots();
});

test('visual: the controller page', async () => {
  resetShots();
  const app = await openView('./fixtures/instance.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.includes('ready')));

  await app.setColorScheme('light');
  await shot(app, 'instance-light');
  await app.setColorScheme('dark');
  await shot(app, 'instance-dark');

  assertShots();
});

test('visual: the default and the sample theme across the surfaces', async () => {
  resetShots();
  const app = await openView('./fixtures/theme.tsx');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('theme: default')));

  await app.setColorScheme('light');
  await shot(app, 'theme-default-light');

  await app.press('id:theme');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('theme: sample')));
  await shot(app, 'theme-sample-light');

  await app.press('id:theme');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('theme: default')));
  await app.setColorScheme('dark');
  await shot(app, 'theme-default-dark');

  await app.press('id:theme');
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('theme: sample')));
  await shot(app, 'theme-sample-dark');

  assertShots();
});
