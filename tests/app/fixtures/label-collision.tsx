// The label-collision canvas: five labelled edges share one straight route,
// so their labels stack on the midpoint by default; the buttons switch
// labelCollision between off, hide and dodge to exercise the collision pass.

import { View, signal } from 'nsh';
import { Controller, type LabelCollision } from 'nsh-flow';
import { FlowCanvas, mountFixtureEntry, readout, textAction } from './shared';

const LABELS = ['One', 'Two', 'Three', 'Four', 'Five'];

const flow = new Controller({
  initialNodes: [
    {
      id: 'a',
      x: 20,
      y: 100,
      width: 150,
      height: 56,
      selected: false,
      label: 'A',
      draggable: null,
      data: null,
    },
    {
      id: 'b',
      x: 520,
      y: 100,
      width: 150,
      height: 56,
      selected: false,
      label: 'B',
      draggable: null,
      data: null,
    },
  ],
  initialEdges: LABELS.map((label, index) => ({
    id: `e${index + 1}`,
    source: 'a',
    sourceHandle: 'out',
    target: 'b',
    targetHandle: 'in',
    selected: false,
    kind: 'straight' as const,
    label,
    data: null,
  })),
});

const collision = signal<LabelCollision | null>(null);

export function LabelCollisionFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <View class="flex-row flex-wrap items-center gap-2">
        {textAction({
          testID: 'lc-off',
          label: 'No collision',
          onPress: () => collision.set(null),
        })}
        {textAction({
          testID: 'lc-hide',
          label: 'Hide collisions',
          onPress: () => collision.set('hide'),
        })}
        {textAction({
          testID: 'lc-dodge',
          label: 'Dodge collisions',
          onPress: () => collision.set('dodge'),
        })}
      </View>
      {readout('lc-mode', () => `labelCollision ${collision() ?? 'off'}`)}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas flow={flow} labelCollision={collision()} />
      </View>
    </View>
  );
}

mountFixtureEntry(() => <LabelCollisionFixture />);
