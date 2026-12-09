// The events canvas: the full callback log with the corner resizers, so the
// resize lifecycle is observable from the same canvas without navigating.

import { mount, View, signal } from 'nsh';
import { Window } from 'nsh/desktop';
import { Controller } from 'nsh-flow';
import {
  FlowCanvas,
  createEdges,
  createNodes,
  createSink,
  readout,
  renderResizeNode,
} from './shared';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);
const lastEvent = signal('event -');

function recordEvent(line: string): void {
  lastEvent.update((current) => `${current} · ${line}`);
}

function EventsFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      {readout('event-readout', () => lastEvent())}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} sink={sink} renderNode={renderResizeNode} log={recordEvent} />
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <EventsFixture />
  </Window>
));
