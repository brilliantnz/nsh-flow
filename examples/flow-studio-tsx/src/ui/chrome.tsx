// The app's layout vocabulary: sections, surfaces, rows, badges and readouts.
import { Text, View, type JSX } from 'nsh';

export function Row(props: { class?: string; children?: JSX.Element }) {
  return <View class={`flex-row items-center gap-2 ${props.class ?? ''}`}>{props.children}</View>;
}

export function Spacer() {
  return <View class="flex-1" />;
}

export function Divider(props: { class?: string }) {
  return <View class={`h-px bg-border ${props.class ?? ''}`} />;
}

export function Surface(props: { class?: string; children?: JSX.Element }) {
  return (
    <View class={`rounded-(--radius) border border-border bg-card ${props.class ?? ''}`}>
      {props.children}
    </View>
  );
}

export function Section(props: {
  title: string;
  hint?: string;
  trailing?: JSX.Element;
  class?: string;
  children?: JSX.Element;
}) {
  return (
    <View class={`gap-2 ${props.class ?? ''}`}>
      <View class="flex-row items-center gap-2">
        <Text class="text-sm font-semibold tracking-tight text-foreground">{props.title}</Text>
        {props.hint ? (
          <Text class="flex-1 text-xs text-muted-foreground">{props.hint}</Text>
        ) : (
          <Spacer />
        )}
        {props.trailing}
      </View>
      {props.children}
    </View>
  );
}

export type BadgeTone = 'neutral' | 'primary' | 'success' | 'warning' | 'danger';

const BADGE_TONES: Record<BadgeTone, string> = {
  neutral: 'border-border bg-muted text-muted-foreground',
  primary: 'border-primary/30 bg-primary/10 text-primary',
  success: 'border-success/30 bg-success/10 text-success',
  warning: 'border-warning/30 bg-warning/10 text-warning',
  danger: 'border-destructive/30 bg-destructive/10 text-destructive',
};

export function Badge(props: { label: string; tone?: BadgeTone; class?: string }) {
  return (
    <View
      class={`rounded-sm border px-1.5 py-0.5 ${BADGE_TONES[props.tone ?? 'neutral']} ${props.class ?? ''}`}
    >
      <Text class="text-xs">{props.label}</Text>
    </View>
  );
}

export function Kbd(props: { keys: string }) {
  return (
    <View class="rounded-sm border border-border bg-muted px-1 py-0.5">
      <Text class="font-mono text-xs text-muted-foreground">{props.keys}</Text>
    </View>
  );
}

export function Metric(props: { label: string; value: string }) {
  return (
    <View class="flex-1 gap-0.5 rounded-(--radius) border border-border bg-background px-2 py-1.5">
      <Text class="text-xs text-muted-foreground">{props.label}</Text>
      <Text class="text-sm font-semibold text-foreground tabular-nums">{props.value}</Text>
    </View>
  );
}

export function Empty(props: { title: string; hint?: string; class?: string }) {
  return (
    <View class={`items-center justify-center gap-1 p-4 ${props.class ?? ''}`}>
      <Text class="text-xs font-medium text-foreground">{props.title}</Text>
      {props.hint ? (
        <Text class="text-center text-xs text-muted-foreground">{props.hint}</Text>
      ) : null}
    </View>
  );
}
