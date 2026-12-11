// The node vocabulary: one spec per kind drives the palette, node content,
// handles and inspector readouts.
import type { HandleSide } from 'nsh-flow';
import {
  Boxes,
  Filter,
  GitBranch,
  GitMerge,
  Send,
  SlidersHorizontal,
  Sparkles,
  Waypoints,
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
  | 'badge'
  | 'hub';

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
  // Four-sided anchor demo: targets on top and left, sources on right and
  // bottom (see node-views HubHandles).
  {
    kind: 'hub',
    label: 'Hub',
    hint: 'Four-sided anchors',
    icon: Waypoints,
    group: 'Logic',
    width: 160,
    height: 52,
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
  // The registry demo kind: node-views renders it as a centered label pill
  // with no icon tile or note line, so it reads differently from the
  // workflow nodes inside the same library frame. Size unchanged.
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
  /** Per-node handle hit slop override; absent uses the token/default. */
  hitSlop?: number;
  // Handle sides may also ride in data; the inspector's primary write is the
  // node's top-level sourcePosition/targetPosition payload fields, which the
  // resolvers below read first.
  sourcePosition?: HandleSide;
  targetPosition?: HandleSide;
}

/** The handle side a source handle uses when a node names none. */
export const DEFAULT_SOURCE_SIDE: HandleSide = 'right';

/** The handle side a target handle uses when a node names none. */
export const DEFAULT_TARGET_SIDE: HandleSide = 'left';

/** Whether a value names a node side a handle can sit on. */
export function isHandleSide(value: unknown): value is HandleSide {
  return value === 'left' || value === 'right' || value === 'top' || value === 'bottom';
}

interface SideCarrier {
  sourcePosition?: unknown;
  targetPosition?: unknown;
  data?: unknown;
}

function dataSide(node: SideCarrier, key: 'sourcePosition' | 'targetPosition'): unknown {
  return ((node.data ?? {}) as StudioNodeData)[key];
}

/**
 * A node's source-handle side: its top-level payload field first, then the
 * same key in its data, else the catalog default.
 */
export function sourceSideOf(node: SideCarrier | null | undefined): HandleSide {
  if (!node) return DEFAULT_SOURCE_SIDE;
  if (isHandleSide(node.sourcePosition)) return node.sourcePosition;

  const fromData = dataSide(node, 'sourcePosition');

  return isHandleSide(fromData) ? fromData : DEFAULT_SOURCE_SIDE;
}

/**
 * A node's target-handle side: its top-level payload field first, then the
 * same key in its data, else the catalog default.
 */
export function targetSideOf(node: SideCarrier | null | undefined): HandleSide {
  if (!node) return DEFAULT_TARGET_SIDE;
  if (isHandleSide(node.targetPosition)) return node.targetPosition;

  const fromData = dataSide(node, 'targetPosition');

  return isHandleSide(fromData) ? fromData : DEFAULT_TARGET_SIDE;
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
