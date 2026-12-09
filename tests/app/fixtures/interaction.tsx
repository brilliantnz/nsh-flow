// The interaction canvas: the press, selection, keyboard, focus and auto-pan
// gates. Values start at their library defaults; each button demonstrates
// one non-default value.

import { View, mount, platform, signal } from 'nsh';
import { Window } from 'nsh/desktop';
import { Controller } from 'nsh-flow';
import {
  FlowCanvas,
  createEdges,
  createNodes,
  createSink,
  formatViewport,
  readout,
  textAction,
} from './shared';

const flow = new Controller({ initialNodes: createNodes(), initialEdges: createEdges() });
const sink = createSink(flow);
const nodesDraggable = signal(true);
const elementsSelectable = signal(true);
const deleteKey = signal<string | null>('Backspace');
const multiSelectionKey = platform.os === 'macos' || platform.os === 'ios' ? 'Meta' : 'Control';

function keyText(value: string | null): string {
  return value ?? 'off';
}

function InteractionFixture() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <View class="flex-row flex-wrap items-center gap-2">
        {textAction({
          testID: 'int-nodes-draggable',
          label: 'Nodes draggable',
          onPress: () => nodesDraggable.update((current) => !current),
        })}
        {textAction({
          testID: 'int-elements-selectable',
          label: 'Elements selectable',
          onPress: () => elementsSelectable.update((current) => !current),
        })}
        {textAction({
          testID: 'int-delete-key',
          label: 'Delete key',
          onPress: () =>
            deleteKey.update((current) =>
              current === 'Backspace' ? 'Delete' : current === 'Delete' ? null : 'Backspace',
            ),
        })}
      </View>
      {readout(
        'interaction-readout',
        () =>
          `nodesDraggable ${nodesDraggable() ? 'on' : 'off'} · nodesConnectable on · selectNodesOnDrag on · selectionMode partial · selectionKey Shift · multiSelectionKey ${multiSelectionKey} · zoomActivationKey off · panActivationKey off · nodesFocusable on · edgesFocusable on · disableKeyboardA11y off · autoPanOnNodeFocus on · deleteKey ${keyText(deleteKey())} · elementsSelectable ${elementsSelectable() ? 'on' : 'off'} · elevateNodes on · elevateEdges on · edgeInteractionWidth 20 · liveTracking on · autoPanOnNodeDrag on · autoPanOnConnect on · autoPanOnSelection on · autoPanSpeed 15`,
      )}
      {readout('positions', () => sink.positions())}
      {readout('interaction-viewport', () => formatViewport(sink.viewport()))}
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        <FlowCanvas
          flow={flow}
          sink={sink}
          nodesDraggable={nodesDraggable()}
          nodesConnectable={true}
          selectNodesOnDrag={true}
          selectionMode="partial"
          selectionKeyCode="Shift"
          multiSelectionKeyCode={multiSelectionKey}
          zoomActivationKeyCode={null}
          panActivationKeyCode={null}
          elementsSelectable={elementsSelectable()}
          elevateNodesOnSelect={true}
          elevateEdgesOnSelect={true}
          edgeInteractionWidth={20}
          nodesFocusable={true}
          edgesFocusable={true}
          disableKeyboardA11y={false}
          autoPanOnNodeFocus={true}
          deleteKeyCode={deleteKey()}
          liveTracking={true}
          autoPanOnNodeDrag={true}
          autoPanOnConnect={true}
          autoPanOnSelection={true}
          autoPanSpeed={15}
        />
      </View>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <InteractionFixture />
  </Window>
));
