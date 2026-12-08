import { lastEvent } from '../state';
import { readout } from '../ui';
import { Page, Section } from '../ui/layout';

export function EventsPage() {
  return (
    <Page
      title="Events"
      description="Every NshFlowView callback the gallery can reach: init, viewport and move, pane and pointer, double press, selection and box drag, node and edge drag, resize, delete, reconnect, click-connect, live gesture and change events."
    >
      <Section
        title="Event log"
        description="Each callback appends its line; the log keeps the most recent event last."
      >
        {readout('event-readout', () => lastEvent())}
      </Section>
    </Page>
  );
}
