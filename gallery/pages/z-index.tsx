import { View } from 'nsh';
import { addKindNodes, cycleZIndexMode, kindReadout, zIndexMode } from '../state';
import { readout, textAction } from '../ui';
import { Page, Section } from '../ui/layout';

export function ZIndexPage() {
  return (
    <Page
      title="Z-index and kinds"
      description="Cycle how the canvas computes paint order, then add the built-in input, output and group kinds to see their handles."
    >
      <Section
        title="Paint order"
        description="basic lifts a selection, auto also stacks a group's children above their parent and lifts their edges, manual keeps each item's own zIndex. The mode is a view prop on the shared canvas."
      >
        <View class="flex-row flex-wrap items-center gap-2">
          {textAction({ testID: 'zindex-cycle', label: 'Cycle mode', onPress: cycleZIndexMode })}
          {textAction({ testID: 'kind-add', label: 'Add kinds', onPress: addKindNodes })}
        </View>
        {readout('zindex-readout', () => `mode ${zIndexMode()} · ${kindReadout()}`)}
      </Section>
    </Page>
  );
}
