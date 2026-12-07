import { Text, View } from 'nsh';
import {
  UNCONTROLLED_EDGES,
  UNCONTROLLED_NODES,
  formatViewport,
  panUncontrolledViewport,
  resetUncontrolledViewport,
  uncontrolledViewport,
  zoomUncontrolledViewport,
} from '../state';
import { readout, textAction } from '../ui';
import { Page, Section } from '../ui/layout';

export function UncontrolledPage() {
  return (
    <Page
      title="Uncontrolled"
      description="The prop payloads and local viewport the standalone no-controller app uses. The shared gallery canvas keeps its controller, so the real no-controller canvas is the separate UncontrolledApp entry, with its own canvas mounted without one."
    >
      <Section
        title="Prop-driven viewport"
        description="The nodes and edge below are plain render payloads, not controller data. The buttons move the local viewport signal; UncontrolledApp.tsx mounts one canvas from these props and reports its gestures back through onViewportChange into the same signal."
      >
        <View class="flex-row flex-wrap items-center gap-2">
          <View class="rounded-(--radius) border border-border bg-card px-3 py-2">
            <Text class="text-card-foreground text-sm">{UNCONTROLLED_NODES[0].label}</Text>
          </View>
          <View class="rounded-(--radius) border border-border bg-card px-3 py-2">
            <Text class="text-card-foreground text-sm">{UNCONTROLLED_NODES[1].label}</Text>
          </View>
          <View class="rounded-(--radius) border border-border bg-card px-3 py-2">
            <Text class="text-muted-foreground text-sm">{UNCONTROLLED_EDGES[0].label}</Text>
          </View>
        </View>
        <View class="flex-row flex-wrap items-center gap-2">
          {textAction({
            testID: 'uncontrolled-pan',
            label: 'Pan +40/+20',
            onPress: panUncontrolledViewport,
          })}
          {textAction({
            testID: 'uncontrolled-zoom',
            label: 'Toggle zoom',
            onPress: zoomUncontrolledViewport,
          })}
          {textAction({
            testID: 'uncontrolled-reset',
            label: 'Reset',
            primary: true,
            onPress: resetUncontrolledViewport,
          })}
        </View>
        {readout('uncontrolled-viewport', () => formatViewport(uncontrolledViewport()))}
        {readout(
          'uncontrolled-items',
          () => `${UNCONTROLLED_NODES.length} nodes · ${UNCONTROLLED_EDGES.length} edge`,
        )}
      </Section>
    </Page>
  );
}
