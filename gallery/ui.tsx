import { Text, View, type JSX } from 'nsh';
import { Button } from 'nsh/base';
import { NshFlowHandle, NshFlowNodeResizer, type NodeRender } from 'nsh-flow';
import { route } from './router';

const BUTTON_CLASS =
  'rounded-(--radius) border px-3 py-1.5 transition-transform duration-150 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring active:scale-[0.97] active:opacity-90 motion-reduce:transition-none motion-reduce:active:scale-100';

// A readout line. `value` runs inside the text binding, so every signal it
// reads updates the line in place.
export function readout(testID: string, value: () => string) {
  return (
    <Text testID={testID} class="text-muted-foreground text-sm">
      {value()}
    </Text>
  );
}

// A secondary or primary action button with the gallery's press feedback.
export function textAction(opts: {
  testID: string;
  label: string;
  primary?: boolean;
  onPress: () => void;
}) {
  return actionButton({
    testID: opts.testID,
    primary: opts.primary,
    onPress: opts.onPress,
    children: (
      <Text
        class={
          opts.primary ? 'text-primary-foreground text-sm' : 'text-secondary-foreground text-sm'
        }
      >
        {opts.label}
      </Text>
    ),
  });
}

// An action button whose content the caller builds, for a label that changes.
export function actionButton(opts: {
  testID: string;
  primary?: boolean;
  onPress: () => void;
  children: JSX.Element;
}) {
  return (
    <Button
      testID={opts.testID}
      onPress={opts.onPress}
      class={`${BUTTON_CLASS} ${
        opts.primary
          ? 'border-primary bg-primary hover:opacity-90'
          : 'border-border bg-secondary hover:bg-muted'
      }`}
    >
      {opts.children}
    </Button>
  );
}

// The node box's label and the note under it.
function nodeLabel(node: NodeRender, note: string) {
  return (
    <View class="flex-1 flex-col items-center justify-center gap-0.5">
      <Text class="text-card-foreground text-sm font-medium">{node.label}</Text>
      <Text class="text-muted-foreground text-xs">{note}</Text>
    </View>
  );
}

// The custom node box: a target handle, the label, a source handle.
export function renderNode(node: NodeRender) {
  return (
    <View class="h-full flex-row items-center justify-between gap-1">
      <NshFlowHandle node={node.id} kind="target" position="left" id="in" />
      {nodeLabel(node, node.id)}
      <NshFlowHandle node={node.id} position="right" id="out" />
    </View>
  );
}

// The node renderer every page shares. The resizers, the handles page's
// variant markup and the ordinary box all live in JSX conditionals on
// `route`, so the mounted node tree updates when the page changes.
export function renderVariantNode(node: NodeRender) {
  return (
    <View class="h-full">
      {route() === 'handles' && node.id === 'a' ? (
        <View class="h-full flex-col items-center justify-between">
          <NshFlowHandle node="a" position="top" id="h-top" offset={16} connectableEnd={false} />
          <View class="w-full flex-1 flex-row items-center justify-between">
            <NshFlowHandle node="a" position="left" id="h-left" offset={-12} />
            {nodeLabel(node, 'a · four sides')}
            <NshFlowHandle node="a" position="right" id="h-right" rule={{ maxConnections: 1 }} />
          </View>
          <NshFlowHandle node="a" position="bottom" id="h-bottom" offset={-16} />
        </View>
      ) : null}
      {route() === 'handles' && node.id === 'b' ? (
        <View class="h-full flex-row items-center justify-between gap-1">
          <NshFlowHandle
            node="b"
            kind="target"
            position="left"
            id="h-target"
            connectableStart={false}
          />
          {nodeLabel(node, 'b · receive only')}
          <NshFlowHandle node="b" position="right" id="h-off" connectable={false} />
        </View>
      ) : null}
      {route() === 'handles' && (node.id === 'a' || node.id === 'b') ? null : (
        <View class="h-full flex-row items-center justify-between gap-1">
          {route() === 'resize' && node.id === 'a' ? (
            <NshFlowNodeResizer nodeId="a" minWidth={100} minHeight={40} />
          ) : route() === 'resize' && node.id === 'c' ? (
            <NshFlowNodeResizer nodeId="c" minWidth={100} minHeight={40} keepAspectRatio />
          ) : null}
          <NshFlowHandle node={node.id} kind="target" position="left" id="in" />
          {nodeLabel(node, node.id)}
          <NshFlowHandle node={node.id} position="right" id="out" />
        </View>
      )}
    </View>
  );
}
