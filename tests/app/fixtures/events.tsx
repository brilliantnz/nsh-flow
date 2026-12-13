// The events canvas: the full callback log with the corner resizers, so the
// resize lifecycle is observable from the same canvas without navigating.

import { View, signal } from 'nsh';
import { Controller } from 'nsh-flow';
import {
  FlowCanvas,
  createEdges,
  createNodes,
  createSink,
  mountFixtureEntry,
  readout,
  renderResizeNode,
} from './shared';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);
const lastEvent = signal('event -');

function recordEvent(line: string): void {
  lastEvent.update((current) => `${current} · ${line}`);
}

export function EventsFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      {readout('event-readout', () => lastEvent())}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas
          flow={flow}
          sink={sink}
          renderNode={(node) =>
            renderResizeNode(node, {
              onResizeStart: (event) => recordEvent(`resize start ${event.node.id}`),
              onResizeEnd: (event) => recordEvent(`resize end ${event.node.id}`),
            })
          }
          log={recordEvent}
        />
      </View>
    </View>
  );
}

mountFixtureEntry(() => <EventsFixture />);
