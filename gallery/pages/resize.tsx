import { lastResize, sizes } from '../state';
import { readout } from '../ui';
import { Page, Section } from '../ui/layout';

export function ResizePage() {
  return (
    <Page
      title="Resize"
      description="Drag the corner handles; node a clamps at its minimum, and node c keeps its aspect ratio."
    >
      <Section
        title="Readouts"
        description="Sizes reports each committed box; the resize line reports the last committed resize."
      >
        {readout('sizes', () => sizes())}
        {readout('resize-readout', () => `resize: ${lastResize()}`)}
      </Section>
    </Page>
  );
}
