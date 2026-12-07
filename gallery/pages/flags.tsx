import { View } from 'nsh';
import {
  addFlagDemo,
  flagEdgeReadout,
  flagNodeReadout,
  toggleFlagEdge,
  toggleFlagNode,
} from '../state';
import { readout, textAction } from '../ui';
import { Page, Section } from '../ui/layout';

export function FlagsPage() {
  return (
    <Page
      title="Item flags"
      description="A demo node and edge carry every per-item flag, position fallback, ARIA name and role, and data payload; the buttons toggle the gates that change what the canvas accepts."
    >
      <Section
        title="Node and edge"
        description="Add both items once, then toggle the gates. Hidden removes an item from paint, hit testing and focus stops; draggable gates a node drag; the edge flags gate selection, deletion, focus, reconnection and the dash animation."
      >
        <View class="flex-row flex-wrap items-center gap-2">
          {textAction({
            testID: 'flag-add',
            label: 'Add demo items',
            primary: true,
            onPress: addFlagDemo,
          })}
          {textAction({
            testID: 'flag-node-hidden',
            label: 'Node hidden',
            onPress: () => toggleFlagNode('hidden'),
          })}
          {textAction({
            testID: 'flag-node-connectable',
            label: 'Node connectable',
            onPress: () => toggleFlagNode('connectable'),
          })}
          {textAction({
            testID: 'flag-node-selectable',
            label: 'Node selectable',
            onPress: () => toggleFlagNode('selectable'),
          })}
          {textAction({
            testID: 'flag-node-focusable',
            label: 'Node focusable',
            onPress: () => toggleFlagNode('focusable'),
          })}
          {textAction({
            testID: 'flag-node-draggable',
            label: 'Node draggable',
            onPress: () => toggleFlagNode('draggable'),
          })}
          {textAction({
            testID: 'flag-edge-hidden',
            label: 'Edge hidden',
            onPress: () => toggleFlagEdge('hidden'),
          })}
          {textAction({
            testID: 'flag-edge-selectable',
            label: 'Edge selectable',
            onPress: () => toggleFlagEdge('selectable'),
          })}
          {textAction({
            testID: 'flag-edge-deletable',
            label: 'Edge deletable',
            onPress: () => toggleFlagEdge('deletable'),
          })}
          {textAction({
            testID: 'flag-edge-focusable',
            label: 'Edge focusable',
            onPress: () => toggleFlagEdge('focusable'),
          })}
          {textAction({
            testID: 'flag-edge-reconnectable',
            label: 'Edge reconnectable',
            onPress: () => toggleFlagEdge('reconnectable'),
          })}
          {textAction({
            testID: 'flag-edge-animated',
            label: 'Edge animated',
            onPress: () => toggleFlagEdge('animated'),
          })}
          {textAction({
            testID: 'flag-edge-label-bg',
            label: 'Edge label background',
            onPress: () => toggleFlagEdge('labelShowBg'),
          })}
        </View>
        {readout('flag-node-readout', () => flagNodeReadout())}
        {readout('flag-edge-readout', () => flagEdgeReadout())}
      </Section>
    </Page>
  );
}
