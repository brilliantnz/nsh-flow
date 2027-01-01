import { expect, test } from 'nsh/test';
import { openFixture } from './tests/harness';

const LABELS = ['One', 'Two', 'Three', 'Four', 'Five'];

function shownLabels(app: { texts(): string[] }): string[] {
  const texts = app.texts();

  return LABELS.filter((label) => texts.includes(label));
}

test('labelCollision hides or dodges overlapping edge labels', async () => {
  const app = await openFixture('./fixtures/label-collision.tsx');
  await app.waitFor('labelCollision off');
  await app.waitUntil(() => shownLabels(app).length === LABELS.length);
  expect(shownLabels(app)).toEqual(LABELS);

  // Off keeps all five labels on the midpoint; Hide places three along the
  // route and drops the two that have no free route point.
  await app.press('id:lc-hide');
  await app.waitUntil(() => app.texts().includes('labelCollision hide'));
  await app.waitUntil(() => shownLabels(app).length === 3);
  expect(shownLabels(app)).toHaveLength(3);

  // Dodge also offsets labels beside the route, so all five remain visible.
  await app.press('id:lc-dodge');
  await app.waitUntil(() => app.texts().includes('labelCollision dodge'));
  await app.waitUntil(() => shownLabels(app).length === LABELS.length);
  expect(shownLabels(app)).toEqual(LABELS);

  await app.press('id:lc-off');
  await app.waitUntil(() => app.texts().includes('labelCollision off'));
  await app.waitUntil(() => shownLabels(app).length === LABELS.length);
});
