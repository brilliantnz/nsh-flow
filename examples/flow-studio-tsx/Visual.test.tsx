// Visual baselines for the studio. Headless runs draw nothing, so the
// screenshot is skipped there; run it on a drawing target to save the files:
//   nsh test --target macos Visual.test.tsx
import { open, test } from 'nsh/test';

function capture(name: string, colorScheme: 'light' | 'dark') {
  test(name, async () => {
    const app = await open('./App.tsx', {
      width: 1360,
      height: 860,
      colorScheme,
      clock: {},
    });

    await app.waitFor('Webhook');
    await app.waitUntil(() => app.layout('label:handle start source out') !== null);

    // A headless run draws nothing and rejects; the app's text is the check
    // that it opened either way.
    await app.screenshot(`shots/studio-${colorScheme}.png`).catch(() => null);
  });
}

capture('studio light', 'light');
capture('studio dark', 'dark');
