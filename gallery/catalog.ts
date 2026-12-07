// Every page of the gallery, in the sidebar's groups and order.

import type { JSX } from 'nsh';
import { EdgeOptionsPage } from './pages/edge-options';
import { EdgesPage } from './pages/edges';
import { EventsPage } from './pages/events';
import { FlagsPage } from './pages/flags';
import { HandlesPage } from './pages/handles';
import { InstancePage } from './pages/instance';
import { InteractionPage } from './pages/interaction';
import { NodesPage } from './pages/nodes';
import { OverlaysPage } from './pages/overlays';
import { PanelsPage } from './pages/panels';
import { RegistriesPage } from './pages/registries';
import { ResizeControlsPage } from './pages/resize-controls';
import { ResizePage } from './pages/resize';
import { SubflowsPage } from './pages/subflows';
import { ZIndexPage } from './pages/z-index';
import { ThemePage } from './pages/theme';
import { UncontrolledPage } from './pages/uncontrolled';
import { ViewportOptionsPage } from './pages/viewport-options';
import { ViewportPage } from './pages/viewport';

export interface PageEntry {
  id: string;
  label: string;
  page: () => JSX.Element;
}

export interface PageGroup {
  title: string;
  pages: PageEntry[];
}

export const catalog: PageGroup[] = [
  {
    title: 'Canvas',
    pages: [
      { id: 'viewport', label: 'Viewport', page: ViewportPage },
      { id: 'nodes', label: 'Nodes', page: NodesPage },
      { id: 'resize', label: 'Resize', page: ResizePage },
      { id: 'edges', label: 'Edges', page: EdgesPage },
    ],
  },
  {
    title: 'Presentation',
    pages: [
      { id: 'events', label: 'Events', page: EventsPage },
      { id: 'overlays', label: 'Overlays', page: OverlaysPage },
      { id: 'theme', label: 'Theme', page: ThemePage },
    ],
  },
  {
    title: 'API',
    pages: [
      { id: 'panels', label: 'Panels', page: PanelsPage },
      { id: 'handles', label: 'Handles', page: HandlesPage },
      { id: 'resize-controls', label: 'Resize controls', page: ResizeControlsPage },
      { id: 'registries', label: 'Type registries', page: RegistriesPage },
      { id: 'edge-options', label: 'Edge options', page: EdgeOptionsPage },
      { id: 'flags', label: 'Item flags', page: FlagsPage },
      { id: 'subflows', label: 'Sub-flows', page: SubflowsPage },
      { id: 'z-index', label: 'Z-index and kinds', page: ZIndexPage },
    ],
  },
  {
    title: 'Coverage',
    pages: [
      { id: 'viewport-options', label: 'Viewport options', page: ViewportOptionsPage },
      { id: 'interaction', label: 'Interaction', page: InteractionPage },
      { id: 'instance', label: 'Controller', page: InstancePage },
      { id: 'uncontrolled', label: 'Uncontrolled', page: UncontrolledPage },
    ],
  },
];

export const pages = catalog.flatMap((group) => group.pages);

export const pageById = (id: string): PageEntry => pages.find((page) => page.id === id) ?? pages[0];
