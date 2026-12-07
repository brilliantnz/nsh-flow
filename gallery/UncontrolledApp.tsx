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
// controller, so the view draws the props it is given and reports gestures
// back through onViewportChange.
function UncontrolledApp() {
  return (
    <View class="flex-1 flex-col gap-3 bg-background px-6 py-5">
      <Page
        title="Uncontrolled"
        description="One canvas mounted with no controller: it draws the node and edge payloads below and reports every gesture through onViewportChange."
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
          nodes={UNCONTROLLED_NODES}
          edges={UNCONTROLLED_EDGES}
          viewport={uncontrolledViewport()}
          onViewportChange={(event) => uncontrolledViewport.set(event.viewport)}
          ariaLabelConfig={{ flow: 'Zone de flux' }}
          attribution={false}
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
