import { signal } from 'nsh';

// The gallery's router is in memory only: the app is native, so there is no
// address, history entry or web host to keep in step. `route` names the page
// the shell mounts; `navigate` is the one write.
export const route = signal<string>('viewport');

export function navigate(id: string): void {
  if (id === route()) return;

  route.set(id);
}
