// The wiretap: a bounded, newest-first log of every canvas event the studio
// subscribes to, with a category filter and a pause switch.
import { computed, signal } from 'nsh';

export type EventCategory =
  | 'node'
  | 'edge'
  | 'connect'
  | 'viewport'
  | 'selection'
  | 'delete'
  | 'resize'
  | 'gesture'
  | 'run'
  | 'app'
  | 'system';

export interface WireEvent {
  seq: number;
  category: EventCategory;
  name: string;
  detail: string;
}

export const EVENT_CATEGORIES: { value: EventCategory | 'all'; label: string }[] = [
  { value: 'all', label: 'All' },
  { value: 'node', label: 'Node' },
  { value: 'edge', label: 'Edge' },
  { value: 'connect', label: 'Connect' },
  { value: 'viewport', label: 'Viewport' },
  { value: 'selection', label: 'Select' },
  { value: 'delete', label: 'Delete' },
  { value: 'resize', label: 'Resize' },
  { value: 'run', label: 'Run' },
  { value: 'app', label: 'App' },
  { value: 'system', label: 'System' },
];

const MAX_EVENTS = 240;
const entries = signal<WireEvent[]>([]);
let nextSeq = 1;

export const wirePaused = signal(false);
export const wireFilter = signal<EventCategory | 'all'>('all');
export const wireCollapsed = signal(false);

/** Every recorded event, newest first. */
export const wireEvents = () => entries();

/** The events the current filter shows. */
export const visibleEvents = computed(() => {
  const filter = wireFilter();

  return filter === 'all' ? entries() : entries().filter((event) => event.category === filter);
});

/** Records one event unless the wiretap is paused. */
export function recordEvent(category: EventCategory, name: string, detail = ''): void {
  if (wirePaused()) return;

  const event: WireEvent = { seq: nextSeq++, category, name, detail };
  entries.update((current) => [event, ...current].slice(0, MAX_EVENTS));
}

/** Empties the log; the sequence keeps counting. */
export function clearEvents(): void {
  entries.set([]);
}

/** Pauses or resumes recording. */
export function toggleWirePause(): void {
  wirePaused.update((paused) => !paused);
}

/** Shows or folds the event list. */
export function toggleWireCollapsed(): void {
  wireCollapsed.update((collapsed) => !collapsed);
}
