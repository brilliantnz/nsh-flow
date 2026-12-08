// What the gallery's tests share: the window size and opening a page through
// the sidebar the way a reader does.

import { open, type App } from 'nsh/test';

/** The window the tests open: wide enough for the sidebar and tall enough
 * that the canvas keeps its share below the page's scrolling band. */
export const WIDTH = 1440;
export const HEIGHT = 900;

export type Options = NonNullable<Parameters<typeof open>[1]>;

/** Opens the gallery on its default page. */
export async function openGallery(options: Options = {}): Promise<App> {
  return open('./App.tsx', { width: WIDTH, height: HEIGHT, ...options });
}

/** Opens the gallery, then presses the sidebar entry for page `id`. */
export async function openPage(id: string, options: Options = {}): Promise<App> {
  const app = await openGallery(options);
  await app.press(`id:nav-${id}`);

  return app;
}
