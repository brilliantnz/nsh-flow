import { edgeKinds, edges, lastConnection, lastEnd, lastStart } from '../state';
import { readout } from '../ui';
import { Page, Section } from '../ui/layout';

export function EdgesPage() {
  return (
    <Page
      title="Edges"
      description="Every route kind, both marker kinds, labels, handles, connection rules, click-to-connect, and reconnection."
    >
      <Section
        title="Readouts"
        description="Edges lists the committed connections; the kinds line shows the stored route, label, animation and markers."
      >
        {readout('edges', () => edges())}
        {readout('edge-kinds', () => edgeKinds())}
        {readout(
          'connection',
          () => `connection: ${lastConnection()} · end: ${lastEnd()} · start: ${lastStart()}`,
        )}
      </Section>
    </Page>
  );
}
