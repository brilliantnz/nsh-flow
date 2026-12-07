import { lastConnection, lastStart } from '../state';
import { readout } from '../ui';
import { Page, Section } from '../ui/layout';

export function HandlesPage() {
  return (
    <Page
      title="Handles"
      description="Four sides, offsets and per-handle gates on node a; a target that cannot start and a source that cannot connect on node b."
    >
      <Section
        title="Configuration"
        description="Node a puts source handles on all four sides, offsets top and left, turns off dropping on the top handle and caps the right handle at one connection. Node b's target cannot start a gesture and its source cannot connect."
      >
        {readout(
          'handle-config',
          () =>
            'a source: left -12 · top 16 (no drop) · bottom 0 · right 0 (max 1) · b target: left (no start) · b source: right (off)',
        )}
        {readout('handle-events', () => `connection: ${lastConnection()} · start: ${lastStart()}`)}
      </Section>
    </Page>
  );
}
