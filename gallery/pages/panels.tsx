import { View } from 'nsh';
import {
  NODE_TOOLBAR_GROUP,
  cycleEdgeToolbarAlign,
  cycleEdgeToolbarPosition,
  cycleNodeToolbarAlign,
  cycleNodeToolbarPosition,
  controlEvents,
  customPresses,
  edgeToolbarAlign,
  edgeToolbarPosition,
  formatToolbar,
  formatViewport,
  nodeToolbarAlign,
  nodeToolbarPosition,
  viewport,
} from '../state';
import { readout, textAction } from '../ui';
import { Page, Section } from '../ui/layout';

export function PanelsPage() {
  return (
    <Page
      title="Panels"
      description="Every panel position, both toolbars' sides and alignments, horizontal controls, the minimap variants, styled edge text and both flow-space portals."
    >
      <Section
        title="Toolbars"
        description="Cycle the node and edge toolbars through every ToolbarPosition and ToolbarAlign value; the canvas follows the readout."
      >
        {readout('controls-events', () => controlEvents())}
        {readout('custom-presses', () => `custom: ${customPresses()}`)}
        <View class="flex-row flex-wrap items-center gap-2">
          {textAction({
            testID: 'panel-node-position',
            label: 'Node position',
            onPress: cycleNodeToolbarPosition,
          })}
          {textAction({
            testID: 'panel-node-align',
            label: 'Node align',
            onPress: cycleNodeToolbarAlign,
          })}
          {textAction({
            testID: 'panel-edge-position',
            label: 'Edge position',
            onPress: cycleEdgeToolbarPosition,
          })}
          {textAction({
            testID: 'panel-edge-align',
            label: 'Edge align',
            onPress: cycleEdgeToolbarAlign,
          })}
        </View>
        {readout(
          'panel-toolbar-readout',
          () =>
            `${formatToolbar('node toolbar', nodeToolbarPosition(), nodeToolbarAlign())} · ${formatToolbar('edge toolbar', edgeToolbarPosition(), edgeToolbarAlign())}`,
        )}
        {readout('viewport-readout', () => formatViewport(viewport()))}
        {readout('toolbar-group', () => `node toolbar group: ${NODE_TOOLBAR_GROUP.join(',')}`)}
      </Section>
    </Page>
  );
}
