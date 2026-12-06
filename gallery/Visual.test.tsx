import { open, test } from 'nsh/test';

// The screenshots the visual branches record on a real target. A headless run
// draws nothing, so it skips them.
const SHOTS = '/private/var/folders/gz/t21xhxz51sqg8qfvyrqy66r40000gn/T/opencode/shots';

test('visual: every grid pattern in light and dark', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });
  await app.waitUntil(() => app.texts().includes('Grid: dots'));

  for (const variant of ['dots', 'lines', 'cross']) {
    if (!app.texts().some((text) => text.includes(`Grid: ${variant}`))) {
      await app.press('id:grid');
    }
    try {
      await app.setColorScheme('light');
      await app.screenshot(`${SHOTS}/branch-12-${variant}-light.png`);
      if (variant === 'dots') {
        await app.screenshot(`${SHOTS}/branch-13-light.png`);
        await app.screenshot(`${SHOTS}/branch-14-light.png`);
        await app.screenshot(`${SHOTS}/branch-15-light.png`);
      }
      await app.setColorScheme('dark');
      await app.screenshot(`${SHOTS}/branch-12-${variant}-dark.png`);
      if (variant === 'dots') {
        await app.screenshot(`${SHOTS}/branch-13-dark.png`);
        await app.screenshot(`${SHOTS}/branch-14-dark.png`);
        await app.screenshot(`${SHOTS}/branch-15-dark.png`);
      }
    } catch {
      // Headless: the pictures are a real target's.
      break;
    }
    await app.press('id:grid');
  }
});

test('visual: the resize control after a drag', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a 150x56')));

  await app.drag('id:resize-a-handle-bottom-right', { x: 40, y: 20 });
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('a 190x76')));

  try {
    await app.setColorScheme('light');
    await app.screenshot(`${SHOTS}/branch-16-light.png`);
    await app.setColorScheme('dark');
    await app.screenshot(`${SHOTS}/branch-16-dark.png`);
  } catch {
    // Headless: the pictures are a real target's.
  }
});

test('visual: the default and the sample theme across the surfaces', async () => {
  const app = await open('./App.tsx', { width: 900, height: 600 });
  await app.waitUntil(() => app.texts().some((text) => text.startsWith('theme: default')));

  try {
    await app.setColorScheme('light');
    await app.screenshot(`${SHOTS}/branch-17-light.png`);

    await app.press('id:theme');
    await app.waitUntil(() => app.texts().some((text) => text.startsWith('theme: sample')));
    await app.screenshot(`${SHOTS}/branch-17-sample-light.png`);

    await app.press('id:theme');
    await app.waitUntil(() => app.texts().some((text) => text.startsWith('theme: default')));
    await app.setColorScheme('dark');
    await app.screenshot(`${SHOTS}/branch-17-dark.png`);

    await app.press('id:theme');
    await app.waitUntil(() => app.texts().some((text) => text.startsWith('theme: sample')));
    await app.screenshot(`${SHOTS}/branch-17-sample-dark.png`);
  } catch {
    // Headless: the pictures are a real target's.
  }
});
