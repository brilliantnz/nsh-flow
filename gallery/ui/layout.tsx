import { Text, View, type JSX } from 'nsh';

// The gallery's page layout: one type scale (title, section, body, caption),
// one spacing scale, and theme tokens only. Every page composes these instead
// of repeating its own header and surface.

// A page: its title and one line under it, then its sections and canvas demo.
export function Page(props: { title: string; description: string; children?: JSX.Element }) {
  return (
    <View class="shrink-0 flex-col gap-3">
      <View class="gap-1">
        <Text class="text-3xl font-semibold tracking-tight text-foreground">{props.title}</Text>
        <Text class="max-w-[640px] text-base leading-7 text-muted-foreground">
          {props.description}
        </Text>
      </View>
      {props.children}
    </View>
  );
}

// A titled block: a readout group, a toolbar, or the prose above a demo.
export function Section(props: {
  title: string;
  description?: string;
  class?: string;
  children?: JSX.Element;
}) {
  return (
    <View class={`gap-2 ${props.class ?? ''}`}>
      <View class="gap-0.5">
        <Text class="text-xl font-semibold tracking-tight text-foreground">{props.title}</Text>
        <If when={props.description}>
          <Text class="max-w-[640px] text-sm leading-6 text-muted-foreground">
            {props.description!}
          </Text>
        </If>
      </View>
      {props.children}
    </View>
  );
}

// A demo surface: the canvas or a control group inside one hairline frame,
// with an optional muted caption under it.
export function Demo(props: { children?: JSX.Element; class?: string; label?: string }) {
  return (
    <View class={`flex-1 min-w-0 min-h-0 flex-col gap-2 ${props.class ?? ''}`}>
      <View class="flex-1 min-w-0 min-h-0 flex-col rounded-(--radius) border border-border bg-background">
        {props.children}
      </View>
      <If when={props.label}>
        <Text class="px-1 text-xs text-muted-foreground">{props.label!}</Text>
      </If>
    </View>
  );
}
