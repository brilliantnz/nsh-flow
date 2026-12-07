import { mount, View } from 'nsh';
import { Window } from 'nsh/desktop';
import { NshFlowView } from 'nsh-flow';
import {
  UNCONTROLLED_EDGES,
  UNCONTROLLED_NODES,
  formatViewport,
  panUncontrolledViewport,
  resetUncontrolledViewport,
  uncontrolledViewport,
  zoomUncontrolledViewport,
} from './state';
import { readout, textAction } from './ui';
import { Demo, Page, Section } from './ui/layout';

// The standalone no-controller demo: this app mounts one NshFlowView with no
// controller. `defaultNodes` / `defaultEdges` seed the canvas's own lists once,
// and the viewport prop plus `onViewportChange` keep the buttons and the
// gesture reports in step.
function UncontrolledApp() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <Page
        title="Uncontrolled"
        description="One canvas mounted with no controller: defaultNodes and defaultEdges seed its own lists once, and the viewport prop keeps the buttons and the gesture reports in step."
      >
        <Section
          title="Prop-driven viewport"
          description="The buttons move the local viewport signal; dragging the empty canvas writes the same signal from the view's own report."
        >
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
      <Demo class="flex-1 min-h-0">
        <NshFlowView
          defaultNodes={UNCONTROLLED_NODES}
          defaultEdges={UNCONTROLLED_EDGES}
          viewport={uncontrolledViewport()}
          onViewportChange={(event) => uncontrolledViewport.set(event.viewport)}
          ariaLabelConfig={{ flow: 'Zone de flux' }}
          attributionPosition="topLeft"
          testID="flow"
          class="flex-1 min-h-0"
        />
      </Demo>
    </View>
  );
}

mount(() => (
  <Window id="main">
    <UncontrolledApp />
  </Window>
));
