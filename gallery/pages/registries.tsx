import { View } from 'nsh';
import { addRegistryEdge, addRegistryNode, registryReadout } from '../state';
import { readout, textAction } from '../ui';
import { Page, Section } from '../ui/layout';

export function RegistriesPage() {
  return (
    <Page
      title="Type registries"
      description="Register a renderer for a custom node and edge kind, then add one of each and watch the canvas draw the registered content."
    >
      <Section
        title="Custom kinds"
        description="NshFlowNodeType draws gallery-node; NshFlowEdgeType draws gallery-edge at the edge's label point. Add the node before its edge so both endpoints exist."
      >
        <View class="flex-row flex-wrap items-center gap-2">
          {textAction({ testID: 'registry-add-node', label: 'Add node', onPress: addRegistryNode })}
          {textAction({ testID: 'registry-add-edge', label: 'Add edge', onPress: addRegistryEdge })}
        </View>
        {readout('registry-readout', () => registryReadout())}
      </Section>
    </Page>
  );
}
