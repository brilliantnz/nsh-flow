import { Scroll, View } from 'nsh';
import {
  cycleAutoPanSpeed,
  formatViewport,
  cycleDeleteKey,
  cycleEdgeInteractionWidth,
  cycleSelectionMode,
  formatInteractionOptions,
  lastDelete,
  positions,
  toggleAutoPanOnConnect,
  toggleAutoPanOnNodeDrag,
  toggleAutoPanOnNodeFocus,
  toggleAutoPanOnSelection,
  toggleDisableKeyboardA11y,
  toggleEdgesFocusable,
  toggleElementsSelectable,
  toggleElevateEdgesOnSelect,
  toggleElevateNodesOnSelect,
  toggleLiveTracking,
  toggleMultiSelectionKey,
  toggleNodesConnectable,
  toggleNodesDraggable,
  toggleNodesFocusable,
  togglePanActivationKey,
  toggleSelectNodesOnDrag,
  toggleSelectionKey,
  toggleZoomActivationKey,
  viewport,
} from '../state';
import { readout, textAction } from '../ui';
import { Page, Section } from '../ui/layout';

export function InteractionPage() {
  return (
    <Page
      title="Interaction"
      description="The press, selection, keyboard, focus and auto-pan gates. Values start at their library defaults; every change here is the deliberate demonstration of a non-default value. deleteKeyCode registers its shortcut once at mount, so its control reports the prop value without re-binding the live key. Hold the secondary mouse button and drag over empty pane to pan; the readout follows."
    >
      <Section
        title="Gates"
        description="nodesDraggable and elementsSelectable have behavioural tests; deleteKeyCode reports a value; the other switches report below."
      >
        <View class="flex-row flex-wrap items-center gap-2">
          {textAction({
            testID: 'int-nodes-draggable',
            label: 'Nodes draggable',
            onPress: toggleNodesDraggable,
          })}
          {textAction({
            testID: 'int-nodes-connectable',
            label: 'Nodes connectable',
            onPress: toggleNodesConnectable,
          })}
          {textAction({
            testID: 'int-select-on-drag',
            label: 'Select on drag',
            onPress: toggleSelectNodesOnDrag,
          })}
          {textAction({
            testID: 'int-selection-mode',
            label: 'Selection mode',
            onPress: cycleSelectionMode,
          })}
          {textAction({
            testID: 'int-elements-selectable',
            label: 'Elements selectable',
            onPress: toggleElementsSelectable,
          })}
          {textAction({
            testID: 'int-elevate-nodes',
            label: 'Elevate nodes',
            onPress: toggleElevateNodesOnSelect,
          })}
          {textAction({
            testID: 'int-elevate-edges',
            label: 'Elevate edges',
            onPress: toggleElevateEdgesOnSelect,
          })}
          {textAction({
            testID: 'int-edge-width',
            label: 'Edge hit width',
            onPress: cycleEdgeInteractionWidth,
          })}
          {textAction({
            testID: 'int-nodes-focusable',
            label: 'Nodes focusable',
            onPress: toggleNodesFocusable,
          })}
          {textAction({
            testID: 'int-edges-focusable',
            label: 'Edges focusable',
            onPress: toggleEdgesFocusable,
          })}
          {textAction({
            testID: 'int-disable-a11y',
            label: 'Disable keyboard a11y',
            onPress: toggleDisableKeyboardA11y,
          })}
          {textAction({
            testID: 'int-focus-pan',
            label: 'Auto-pan on focus',
            onPress: toggleAutoPanOnNodeFocus,
          })}
          {textAction({
            testID: 'int-selection-key',
            label: 'Selection key',
            onPress: toggleSelectionKey,
          })}
          {textAction({
            testID: 'int-multi-key',
            label: 'Multi selection key',
            onPress: toggleMultiSelectionKey,
          })}
          {textAction({
            testID: 'int-zoom-key',
            label: 'Zoom activation key',
            onPress: toggleZoomActivationKey,
          })}
          {textAction({
            testID: 'int-pan-key',
            label: 'Pan activation key',
            onPress: togglePanActivationKey,
          })}
          {textAction({
            testID: 'int-delete-key',
            label: 'Delete key',
            onPress: cycleDeleteKey,
          })}
          {textAction({
            testID: 'int-live-tracking',
            label: 'Live tracking',
            onPress: toggleLiveTracking,
          })}
          {textAction({
            testID: 'int-autopan-drag',
            label: 'Auto-pan on drag',
            onPress: toggleAutoPanOnNodeDrag,
          })}
          {textAction({
            testID: 'int-autopan-connect',
            label: 'Auto-pan on connect',
            onPress: toggleAutoPanOnConnect,
          })}
          {textAction({
            testID: 'int-autopan-selection',
            label: 'Auto-pan on selection',
            onPress: toggleAutoPanOnSelection,
          })}
          {textAction({
            testID: 'int-autopan-speed',
            label: 'Auto-pan speed',
            onPress: cycleAutoPanSpeed,
          })}
        </View>
        <Scroll class="h-16">
          <View class="gap-1">
            {readout('interaction-readout', () => formatInteractionOptions())}
            {readout('positions', () => positions())}
            {readout('interaction-viewport', () => formatViewport(viewport()))}
            {readout('deleted', () => `deleted: ${lastDelete()}`)}
          </View>
        </Scroll>
      </Section>
    </Page>
  );
}
