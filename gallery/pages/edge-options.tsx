import { Text, View } from 'nsh';
import {
  addOptionEdge,
  connectionLineKind,
  connectionMode,
  cycleConnectionLineKind,
  cycleOptionEdgeInteractionWidth,
  cycleOptionEdgeMetadata,
  cycleOptionEdgePadding,
  cycleOptionEdgeRadius,
  cycleOptionEdgeZIndex,
  edgesReconnectable,
  optionEdgeReadout,
  toggleConnectionMode,
  toggleEdgesReconnectable,
  toggleOptionEdgeFlag,
} from '../state';
import { actionButton, readout, textAction } from '../ui';
import { Page, Section } from '../ui/layout';

export function EdgeOptionsPage() {
  return (
    <Page
      title="Edge options"
      description="The in-progress connection line kinds, the pairing mode, the connection and reconnect radii, a custom line renderer, and every per-edge option and flag on one demo edge."
    >
      <Section
        title="View options"
        description="Cycle all five ConnectionLineKind values; the canvas binds the view's line kind, the custom line renderer and its container class, both hit radii and the reconnect gate while this page shows."
      >
        <View class="flex-row flex-wrap items-center gap-2">
          {actionButton({
            testID: 'option-line',
            onPress: cycleConnectionLineKind,
            children: (
              <Text class="text-secondary-foreground text-sm">Line: {connectionLineKind()}</Text>
            ),
          })}
          {actionButton({
            testID: 'option-mode',
            onPress: toggleConnectionMode,
            children: (
              <Text class="text-secondary-foreground text-sm">Mode: {connectionMode()}</Text>
            ),
          })}
          {actionButton({
            testID: 'option-reconnect',
            onPress: toggleEdgesReconnectable,
            children: (
              <Text class="text-secondary-foreground text-sm">
                Reconnect: {edgesReconnectable() ? 'on' : 'off'}
              </Text>
            ),
          })}
          {textAction({
            testID: 'option-add-edge',
            label: 'Add demo edge',
            primary: true,
            onPress: addOptionEdge,
          })}
        </View>
      </Section>
      <Section
        title="Demo edge"
        description="The demo edge carries marker width and height, a curvature and an explicit bend center; the buttons toggle its flags and metadata in place."
      >
        <View class="flex-row flex-wrap items-center gap-2">
          {textAction({
            testID: 'option-selectable',
            label: 'Selectable',
            onPress: () => toggleOptionEdgeFlag('selectable'),
          })}
          {textAction({
            testID: 'option-deletable',
            label: 'Deletable',
            onPress: () => toggleOptionEdgeFlag('deletable'),
          })}
          {textAction({
            testID: 'option-focusable',
            label: 'Focusable',
            onPress: () => toggleOptionEdgeFlag('focusable'),
          })}
          {textAction({
            testID: 'option-reconnectable',
            label: 'Edge reconnectable',
            onPress: () => toggleOptionEdgeFlag('reconnectable'),
          })}
          {textAction({
            testID: 'option-hidden',
            label: 'Hidden',
            onPress: () => toggleOptionEdgeFlag('hidden'),
          })}
          {textAction({
            testID: 'option-animated',
            label: 'Animated',
            onPress: () => toggleOptionEdgeFlag('animated'),
          })}
          {textAction({
            testID: 'option-label-bg',
            label: 'Label background',
            onPress: () => toggleOptionEdgeFlag('labelShowBg'),
          })}
          {textAction({
            testID: 'option-padding',
            label: 'Label padding',
            onPress: cycleOptionEdgePadding,
          })}
          {textAction({
            testID: 'option-radius',
            label: 'Label radius',
            onPress: cycleOptionEdgeRadius,
          })}
          {textAction({
            testID: 'option-interaction',
            label: 'Hit width',
            onPress: cycleOptionEdgeInteractionWidth,
          })}
          {textAction({
            testID: 'option-z',
            label: 'Z index',
            onPress: cycleOptionEdgeZIndex,
          })}
          {textAction({
            testID: 'option-metadata',
            label: 'ARIA and type',
            onPress: cycleOptionEdgeMetadata,
          })}
        </View>
        {readout('option-readout', () => optionEdgeReadout())}
      </Section>
    </Page>
  );
}
