import { open, test } from 'nsh/test';

test('a tap counts', async () => {
  const app = await open('./App.tsx');
  await app.waitFor('Count: 0');
  await app.press('Tap');
  await app.waitFor('Count: 1');
});
