// The wiretap strip: every recorded canvas event, newest first, with
// category filters and a pause switch.
import { Scroll, Text, View } from 'nsh';
import { ChevronDown, ChevronRight, Pause, Play, Trash2 } from 'nsh-icon-lucide';
import {
  EVENT_CATEGORIES,
  clearEvents,
  toggleWireCollapsed,
  toggleWirePause,
  visibleEvents,
  wireCollapsed,
  wireEvents,
  wireFilter,
  wirePaused,
} from './events';
import { WIRETAP_HEIGHT } from './state';
import { Badge, Chip, Empty, IconButton } from './ui';

function EventRows() {
  return (
    <Each of={visibleEvents()} key={(event) => event.seq}>
      {(event) => (
        <View class="h-5 flex-row items-center gap-2 rounded-sm px-1 hover:bg-muted">
          <Text class="w-8 text-right font-mono text-xs text-muted-foreground tabular-nums">
            {event().seq}
          </Text>
          <Text class="w-14 text-xs text-muted-foreground">{event().category}</Text>
          <Text class="w-24 text-xs text-foreground">{event().name}</Text>
          <View class="min-w-0 flex-1">
            <View selectable>
              <Text class="truncate font-mono text-xs text-muted-foreground tabular-nums">
                {event().detail}
              </Text>
            </View>
          </View>
        </View>
      )}
    </Each>
  );
}

export function Wiretap() {
  return (
    <View
      class={`${wireCollapsed() ? 'h-7' : ''} shrink-0 flex-col border-t border-border bg-card`}
      style={wireCollapsed() ? undefined : { height: WIRETAP_HEIGHT }}
    >
      <View class="h-7 flex-row items-center gap-1 px-2">
        <IconButton
          icon={wireCollapsed() ? ChevronRight : ChevronDown}
          label={wireCollapsed() ? 'Expand wiretap' : 'Collapse wiretap'}
          onPress={toggleWireCollapsed}
          tooltip={false}
        />
        <Text class="text-xs font-semibold text-foreground">Wiretap</Text>
        <Badge label={String(wireEvents().length)} />
        <If when={wirePaused()}>
          <Badge label="paused" tone="warning" />
        </If>
        <View class="flex-1" />
        <IconButton
          icon={wirePaused() ? Play : Pause}
          label={wirePaused() ? 'Resume recording' : 'Pause recording'}
          onPress={toggleWirePause}
          tooltip={false}
        />
        <IconButton icon={Trash2} label="Clear events" onPress={clearEvents} tooltip={false} />
      </View>

      <If when={!wireCollapsed()}>
        <View class="flex-row flex-wrap items-center gap-1 px-2 pb-1">
          <Each of={EVENT_CATEGORIES} key={(category) => category.value}>
            {(category) => (
              <Chip
                label={category().label}
                selected={wireFilter() === category().value}
                onPress={() => wireFilter.set(category().value)}
              />
            )}
          </Each>
        </View>

        <Scroll class="flex-1" contentClass="px-2 pb-1">
          <If when={visibleEvents().length === 0} else={<EventRows />}>
            <Empty
              title="No events yet"
              hint="Press, drag, connect or resize on the canvas; the wiretap records it."
            />
          </If>
        </Scroll>
      </If>
    </View>
  );
}
