import { formatViewport, lastDelete, positions, viewport } from '../state';
import { readout } from '../ui';
import { Page, Section } from '../ui/layout';

export function NodesPage() {
  return (
    <Page
      title="Nodes"
      description="Drag nodes, snap to the grid, respect the extent, and guard deletion while the built-in controls lock the canvas."
    >
      <Section
        title="Readouts"
        description="Positions mark selected nodes with an asterisk; deleted names the nodes and edges the delete key removed."
      >
        {readout('viewport-readout', () => formatViewport(viewport()))}
        {readout('positions', () => positions())}
        {readout('deleted', () => `deleted: ${lastDelete()}`)}
      </Section>
    </Page>
  );
}
