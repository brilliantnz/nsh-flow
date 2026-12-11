// The node palette: searchable kind groups, each press placing a node at the
// canvas center.
import { Scroll, Text, View, signal } from 'nsh';
import { Search } from 'nsh-icon-lucide';
import { PALETTE_GROUPS, NODE_KINDS, type KindSpec } from './catalog';
import {
  addNode,
  finishPaletteDragHere,
  PALETTE_WIDTH,
  palettePressSuppressed,
  startPaletteDrag,
} from './state';
import { Badge, Empty, Icon, ListItem, TextInput } from './ui';

const query = signal('');

function matches(spec: KindSpec, text: string): boolean {
  const needle = text.trim().toLowerCase();

  if (!needle) return true;

  return (
    spec.label.toLowerCase().includes(needle) ||
    spec.hint.toLowerCase().includes(needle) ||
    spec.kind.includes(needle)
  );
}

function matchingCount(): number {
  return NODE_KINDS.filter((spec) => matches(spec, query())).length;
}

export function Palette() {
  return (
    <View class="shrink-0 flex-col border-r border-border bg-card" style={{ width: PALETTE_WIDTH }}>
      <View class="gap-2 px-3 py-2">
        <View class="flex-row items-center gap-1">
          <Text class="text-xs font-semibold text-foreground">Nodes</Text>
          <View class="flex-1" />
          <Badge label={String(NODE_KINDS.length)} />
        </View>
        <View class="flex-row items-center gap-1">
          <Icon icon={Search} size={12} class="text-muted-foreground" />
          <TextInput
            value={query()}
            onChange={query.set}
            placeholder="Search kinds"
            accessibilityLabel="Search node kinds"
            class="flex-1"
          />
        </View>
      </View>

      <Scroll class="flex-1" contentClass="gap-3 px-3 py-3">
        <Each of={PALETTE_GROUPS} key={(group) => group}>
          {(group) => (
            <View class="gap-1">
              <Text class="text-xs font-medium text-muted-foreground">{group()}</Text>
              <Each
                of={NODE_KINDS.filter((spec) => spec.group === group() && matches(spec, query()))}
                key={(spec) => spec.kind}
              >
                {(spec) => (
                  <ListItem
                    onPress={() => {
                      if (palettePressSuppressed()) return;

                      addNode(spec().kind);
                    }}
                    onPressDown={() => startPaletteDrag(spec().kind, { x: 0, y: 0 })}
                    onPressUp={finishPaletteDragHere}
                    accessibilityLabel={`Add ${spec().label} node`}
                    testID={`palette-${spec().kind}`}
                  >
                    <View class="size-5 items-center justify-center rounded-sm bg-muted">
                      <Icon icon={spec().icon} size={12} class="text-muted-foreground" />
                    </View>
                    <View class="min-w-0 flex-1 flex-col items-start">
                      <Text class="text-xs text-foreground">{spec().label}</Text>
                      <Text class="truncate text-xs text-muted-foreground">{spec().hint}</Text>
                    </View>
                  </ListItem>
                )}
              </Each>
            </View>
          )}
        </Each>
        <If when={matchingCount() === 0}>
          <Empty title="No kinds match" hint="Try another word, or clear the search." />
        </If>
      </Scroll>

      <View class="gap-1 border-t border-border px-3 py-2">
        <Text class="text-xs text-muted-foreground">
          Press a kind to place it at the canvas center.
        </Text>
        <Text class="text-xs text-muted-foreground">
          Drop a connection on empty canvas to create and connect a node.
        </Text>
      </View>
    </View>
  );
}
