// What the fixtures' tests share: the window size and opening a fixture
// directly, the way a reader does. Every fixture opens on a manual clock with
// reduced motion, so steps resolve as soon as the app is quiet instead of
// waiting out the 100ms settle a system clock needs between steps.

import { open, type App } from 'nsh/test';

/** The window the tests open: wide enough that the canvas keeps its share
 * below the fixtures' compact control rows. */
export const WIDTH = 1440;
export const HEIGHT = 900;

export type Options = NonNullable<Parameters<typeof open>[1]>;

/** Opens one fixture entry directly. Callers may override any option
 * (width, platform, clock) after the shared defaults. */
export async function openFixture(path: string, options: Options = {}): Promise<App> {
  return open(path, { width: WIDTH, height: HEIGHT, reducedMotion: true, clock: {}, ...options });
}
