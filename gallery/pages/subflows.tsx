import { View } from 'nsh';
import { addSubflowNodes, subflowReadout } from '../state';
import { readout, textAction } from '../ui';
import { Page, Section } from '../ui/layout';

export function SubflowsPage() {
  return (
    <Page
      title="Sub-flows"
      description="A node with parentId sits inside its group: its position is relative to the group's box, and the canvas resolves the chain for painting, hit testing and queries."
    >
      <Section
        title="Group and child"
        description="Add a 320 × 200 group at (620, 320) and a child at (30, 30) inside it with extent 'parent'. The child's measured box is its flow position, not its relative one."
      >
        <View class="flex-row flex-wrap items-center gap-2">
          {textAction({ testID: 'subflow-add', label: 'Add group', onPress: addSubflowNodes })}
        </View>
        {readout('subflow-readout', () => subflowReadout())}
      </Section>
    </Page>
  );
}
