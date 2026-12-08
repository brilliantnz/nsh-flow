// The node vocabulary: one spec per kind drives the palette, node content,
// handles and inspector readouts.
import {
  Boxes,
  Filter,
  GitBranch,
  GitMerge,
  Send,
  SlidersHorizontal,
  Sparkles,
  Zap,
} from 'nsh-icon-lucide';

export type NodeKind =
  | 'trigger'
  | 'filter'
  | 'transform'
  | 'branch'
  | 'merge'
  | 'action'
  | 'group'
  | 'badge';

export interface KindSpec {
  kind: NodeKind;
  label: string;
  hint: string;
  icon: string;
  group: string;
  width: number;
  height: number;
}

export const NODE_KINDS: KindSpec[] = [
  {
    kind: 'trigger',
    label: 'Trigger',
    hint: 'Starts a run',
    icon: Zap,
    group: 'Sources',
    width: 136,
    height: 44,
  },
  {
    kind: 'filter',
    label: 'Filter',
    hint: 'Drops non-matching items',
    icon: Filter,
    group: 'Process',
    width: 140,
    height: 44,
  },
  {
    kind: 'transform',
    label: 'Transform',
    hint: 'Maps the payload',
    icon: SlidersHorizontal,
    group: 'Process',
    width: 140,
    height: 44,
  },
  {
    kind: 'branch',
    label: 'Branch',
    hint: 'Routes yes / no',
    icon: GitBranch,
    group: 'Logic',
    width: 144,
    height: 52,
  },
  {
    kind: 'merge',
    label: 'Merge',
    hint: 'Joins two paths',
    icon: GitMerge,
    group: 'Logic',
    width: 144,
    height: 52,
  },
  {
    kind: 'action',
    label: 'Action',
    hint: 'Calls a service',
    icon: Send,
    group: 'Actions',
    width: 140,
    height: 44,
  },
  {
    kind: 'group',
    label: 'Group',
    hint: 'A resizable subflow',
    icon: Boxes,
    group: 'Layout',
    width: 260,
    height: 140,
  },
  {
    kind: 'badge',
    label: 'Registry',
    hint: 'NshFlowNodeType demo',
    icon: Sparkles,
    group: 'Layout',
    width: 140,
    height: 44,
  },
];

const BY_KIND: Record<string, KindSpec> = Object.fromEntries(
  NODE_KINDS.map((spec) => [spec.kind, spec]),
);

/** The app's node payload: the studio kind rides in data, so the library's
 * own `kind` slot stays free for registry demos. */
export interface StudioNodeData {
  studioKind?: NodeKind;
  note?: string;
  running?: boolean;
  runs?: number;
}

/** Whether a string names one of the studio's kinds. */
export function isNodeKind(value: string | null | undefined): value is NodeKind {
  return value !== null && value !== undefined && value in BY_KIND;
}

/** A node's studio kind: its data first, then the library kind, else action. */
export function nodeKind(node: { kind?: string | null; data?: unknown }): NodeKind {
  const data = (node.data ?? {}) as StudioNodeData;
  const named = data.studioKind ?? node.kind;

  return isNodeKind(named) ? named : 'action';
}

/** The spec of a kind, falling back to an action for unknown kinds. */
export function kindSpec(kind: string | null | undefined): KindSpec {
  return (kind ? BY_KIND[kind] : undefined) ?? BY_KIND.action;
}

/** Palette groups, in display order. */
export const PALETTE_GROUPS = ['Sources', 'Process', 'Logic', 'Actions', 'Layout'];

export type EdgeRoute = 'bezier' | 'straight' | 'step' | 'smoothStep' | 'simpleBezier';

export const EDGE_ROUTE_OPTIONS: { value: EdgeRoute; label: string }[] = [
  { value: 'bezier', label: 'Bezier' },
  { value: 'straight', label: 'Straight' },
  { value: 'step', label: 'Step' },
  { value: 'smoothStep', label: 'Smooth step' },
  { value: 'simpleBezier', label: 'Simple bezier' },
];

export type MarkerChoice = 'none' | 'arrow' | 'arrowClosed';

export const MARKER_OPTIONS: { value: MarkerChoice; label: string }[] = [
  { value: 'none', label: 'None' },
  { value: 'arrow', label: 'Arrow' },
  { value: 'arrowClosed', label: 'Closed arrow' },
];

/** A compact note for a kind, shown when a node has no note of its own. */
export function kindNote(kind: string | null | undefined): string {
  return kindSpec(kind).hint;
}
