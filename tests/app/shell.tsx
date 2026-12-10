// The browsable shell: a gallery-style sidebar over the fixture pages.
// This module must import './fixtures/embed' FIRST, before any fixture:
// ESM evaluates imports in order, so the embedded flag is set before the
// fixture modules evaluate their entry mounts and each entry stands down.
import './fixtures/embed';

import { Scroll, Text, View, signal, type JSX } from 'nsh';
import { Button } from 'nsh/base';
import { EdgeOptionsFixture } from './fixtures/edge-options';
import { EdgesFixture } from './fixtures/edges';
import { EventsFixture } from './fixtures/events';
import { FlagsFixture } from './fixtures/flags';
import { HandlesFixture } from './fixtures/handles';
import { InstanceFixture } from './fixtures/instance';
import { InteractionFixture } from './fixtures/interaction';
import { MainFixture } from './fixtures/main';
import { OverlaysFixture } from './fixtures/overlays';
import { PanelsFixture } from './fixtures/panels';
import { RegistriesFixture } from './fixtures/registries';
import { ResizeControlsFixture } from './fixtures/resize-controls';
import { ResizeFixture } from './fixtures/resize';
import { SubflowsFixture } from './fixtures/subflows';
import { ThemeFixture } from './fixtures/theme';
import { UncontrolledPageFixture } from './fixtures/uncontrolled-page';
import { ViewportOptionsFixture } from './fixtures/viewport-options';
import { ZIndexFixture } from './fixtures/z-index';

// The shell's router is in memory only: the app is native, so there is no
// address, history entry or web host to keep in step. `route` names the
// page the shell mounts; `navigate` is the one write. The default page is
// the main fixture, so opening the entry shows the default canvas.
const route = signal<string>('viewport');

function navigate(id: string): void {
  if (id === route()) return;

  route.set(id);
}

interface PageEntry {
  id: string;
  label: string;
  page: () => JSX.Element;
}

interface PageGroup {
  title: string;
  pages: PageEntry[];
}

// Every fixture page, in the sidebar's groups and order. Each fixture owns
// its module-level controller, so switching pages unmounts one canvas and
// mounts the next with its own preserved viewport — viewports are never
// shared between menus.
const catalog: PageGroup[] = [
  {
    title: 'Canvas',
    pages: [
      { id: 'viewport', label: 'Viewport', page: MainFixture },
      { id: 'resize', label: 'Resize', page: ResizeFixture },
      { id: 'edges', label: 'Edges', page: EdgesFixture },
    ],
  },
  {
    title: 'Presentation',
    pages: [
      { id: 'events', label: 'Events', page: EventsFixture },
      { id: 'overlays', label: 'Overlays', page: OverlaysFixture },
      { id: 'theme', label: 'Theme', page: ThemeFixture },
    ],
  },
  {
    title: 'API',
    pages: [
      { id: 'panels', label: 'Panels', page: PanelsFixture },
      { id: 'handles', label: 'Handles', page: HandlesFixture },
      { id: 'resize-controls', label: 'Resize controls', page: ResizeControlsFixture },
      { id: 'registries', label: 'Type registries', page: RegistriesFixture },
      { id: 'edge-options', label: 'Edge options', page: EdgeOptionsFixture },
      { id: 'flags', label: 'Item flags', page: FlagsFixture },
      { id: 'subflows', label: 'Sub-flows', page: SubflowsFixture },
      { id: 'z-index', label: 'Z-index and kinds', page: ZIndexFixture },
    ],
  },
  {
    title: 'Coverage',
    pages: [
      { id: 'viewport-options', label: 'Viewport options', page: ViewportOptionsFixture },
      { id: 'interaction', label: 'Interaction', page: InteractionFixture },
      { id: 'instance', label: 'Controller', page: InstanceFixture },
      { id: 'uncontrolled', label: 'Uncontrolled', page: UncontrolledPageFixture },
    ],
  },
];

const pages = catalog.flatMap((group) => group.pages);

const pageById = (id: string): PageEntry => pages.find((page) => page.id === id) ?? pages[0];

const NAV_CLASS =
  'w-full flex-row items-center justify-start rounded-(--radius) border px-2 py-1.5 transition-transform duration-150 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring active:scale-[0.97] active:opacity-90 motion-reduce:transition-none motion-reduce:active:scale-100';

// The active page, rebuilt when `route` changes; only one page is mounted.
function currentPage() {
  const Current = pageById(route()).page;

  return <Current />;
}

// The shell's frame: a persistent sidebar built from `catalog` groups, and
// the active fixture page taking the remaining space. Fixtures are full
// pages (controls and canvas together), so the content area mounts the
// selected fixture component directly.
export function Shell() {
  return (
    <View class="flex-1 flex-row bg-background">
      <View
        role="navigation"
        accessibilityLabel="Fixture sections"
        class="w-56 flex-col border-r border-border bg-card"
      >
        <View class="px-4 pt-4 pb-2">
          <Text class="text-foreground text-lg font-semibold">NSH Flow</Text>
        </View>
        <Scroll class="flex-1" contentClass="gap-5 px-3 pb-6">
          <Each of={catalog} key={(group) => group.title}>
            {(group) => (
              <View class="gap-1">
                <Text class="px-2 pb-1 text-muted-foreground text-xs font-medium">
                  {group().title}
                </Text>
                <Each of={group().pages} key={(page) => page.id}>
                  {(page) => (
                    <Button
                      testID={`nav-${page().id}`}
                      selected={route() === page().id}
                      onPress={() => navigate(page().id)}
                      class={`${NAV_CLASS} ${
                        route() === page().id
                          ? 'border-primary bg-primary'
                          : 'border-transparent bg-transparent hover:bg-muted'
                      }`}
                    >
                      <Text
                        class={
                          route() === page().id
                            ? 'text-primary-foreground text-sm font-medium'
                            : 'text-foreground text-sm font-medium'
                        }
                      >
                        {page().label}
                      </Text>
                    </Button>
                  )}
                </Each>
              </View>
            )}
          </Each>
        </Scroll>
      </View>
      <View class="flex-1 min-w-0 min-h-0">{currentPage()}</View>
    </View>
  );
}
