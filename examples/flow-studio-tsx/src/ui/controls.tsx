// The app's styled controls, each a wrapper around its nsh/base element.
import { Text, View, type JSX } from 'nsh';
import {
  Button as BaseButton,
  Input,
  Select,
  Switch,
  Tab,
  Tabs,
  Toggle as BaseToggle,
  ToggleGroup,
  Tooltip,
} from 'nsh/base';
import { ChevronDown, LoaderCircle } from 'nsh-icon-lucide';
import { Icon } from './icon';

export type ControlSize = 'sm' | 'md';
export type ButtonVariant = 'primary' | 'default' | 'ghost' | 'outline' | 'danger';

const PRESS =
  'transition-[transform,opacity,background-color] duration-150 active:scale-[0.97] active:opacity-90 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring motion-reduce:transition-none motion-reduce:active:scale-100 disabled:opacity-40';

const SIZES: Record<ControlSize, string> = {
  sm: 'h-6 px-2 gap-1',
  md: 'h-7 px-2.5 gap-1.5',
};

const SQUARES: Record<ControlSize, string> = {
  sm: 'size-6 p-0',
  md: 'size-7 p-0',
};

const VARIANTS: Record<ButtonVariant, { box: string; text: string }> = {
  primary: {
    box: 'border-primary bg-primary hover:bg-primary/90',
    text: 'text-primary-foreground',
  },
  default: {
    box: 'border-border bg-secondary hover:bg-accent',
    text: 'text-secondary-foreground',
  },
  ghost: {
    box: 'border-transparent bg-transparent hover:bg-accent',
    text: 'text-muted-foreground',
  },
  outline: {
    box: 'border-border bg-transparent hover:bg-accent',
    text: 'text-foreground',
  },
  danger: {
    box: 'border-destructive/40 bg-transparent hover:bg-destructive/10',
    text: 'text-destructive',
  },
};

const TOOLTIP =
  'rounded-(--radius) border border-border bg-popover px-2 py-1 text-xs text-popover-foreground shadow-md';

export interface ButtonProps {
  label?: string;
  icon?: string;
  variant?: ButtonVariant;
  size?: ControlSize;
  selected?: boolean;
  disabled?: boolean;
  onPress?: () => void;
  testID?: string;
  class?: string;
  children?: JSX.Element;
}

export function Button(props: ButtonProps) {
  const variant = () => VARIANTS[props.variant ?? 'default'];
  const size = () => SIZES[props.size ?? 'sm'];

  return (
    <BaseButton
      disabled={props.disabled}
      selected={props.selected}
      onPress={props.onPress}
      testID={props.testID}
      class={`flex-row items-center justify-center rounded-(--radius) border ${size()} ${PRESS} ${variant().box} ${props.class ?? ''}`}
    >
      {props.icon ? <Icon icon={props.icon} size={props.size === 'md' ? 14 : 12} /> : null}
      {props.label ? <Text class={`text-xs ${variant().text}`}>{props.label}</Text> : null}
      {props.children}
    </BaseButton>
  );
}

export interface IconButtonProps {
  icon: string;
  label: string;
  variant?: ButtonVariant;
  size?: ControlSize;
  selected?: boolean;
  disabled?: boolean;
  onPress?: () => void;
  testID?: string;
  tooltip?: boolean;
}

export function IconButton(props: IconButtonProps) {
  const variant = () => VARIANTS[props.variant ?? 'ghost'];

  return (
    <BaseButton
      accessibilityLabel={props.label}
      disabled={props.disabled}
      selected={props.selected}
      onPress={props.onPress}
      testID={props.testID}
      tooltip={
        props.tooltip === false ? undefined : (
          <Tooltip class={TOOLTIP}>
            <Text class="text-xs text-popover-foreground">{props.label}</Text>
          </Tooltip>
        )
      }
      class={`items-center justify-center rounded-(--radius) border ${SQUARES[props.size ?? 'sm']} ${PRESS} ${variant().box}`}
    >
      <Icon icon={props.icon} size={props.size === 'md' ? 14 : 12} class={variant().text} />
    </BaseButton>
  );
}

export interface ListItemProps {
  selected?: boolean;
  disabled?: boolean;
  onPress?: () => void;
  onPressDown?: () => void;
  onPressUp?: () => void;
  accessibilityLabel?: string;
  testID?: string;
  class?: string;
  children?: JSX.Element;
}

/** A full-width row that acts like a button, for palettes and pickers. */
export function ListItem(props: ListItemProps) {
  return (
    <BaseButton
      selected={props.selected}
      disabled={props.disabled}
      onPress={props.onPress}
      onPressDown={props.onPressDown}
      onPressUp={props.onPressUp}
      accessibilityLabel={props.accessibilityLabel}
      testID={props.testID}
      class={`w-full flex-row items-center gap-2 rounded-(--radius) border border-transparent px-1.5 py-1 transition-colors hover:bg-accent active:opacity-80 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring disabled:opacity-40 ${
        props.selected ? 'bg-muted' : ''
      } ${props.class ?? ''}`}
    >
      {props.children}
    </BaseButton>
  );
}

export interface ChipProps {
  label: string;
  selected?: boolean;
  onPress?: () => void;
  class?: string;
}

/** A compact filter chip. */
export function Chip(props: ChipProps) {
  return (
    <BaseButton
      selected={props.selected}
      onPress={props.onPress}
      class={`h-6 flex-row items-center rounded-full border px-2 transition-colors active:opacity-80 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring ${
        props.selected
          ? 'border-primary bg-primary hover:bg-primary/90'
          : 'border-border bg-transparent hover:bg-accent'
      } ${props.class ?? ''}`}
    >
      <Text
        class={`text-xs ${props.selected ? 'text-primary-foreground' : 'text-muted-foreground'}`}
      >
        {props.label}
      </Text>
    </BaseButton>
  );
}

export interface TabBarProps<T extends string> {
  value: T;
  options: readonly { value: T; label: string }[];
  onChange: (value: T) => void;
  accessibilityLabel?: string;
  class?: string;
}

/** A compact tab strip; each tab is a real Tab in one Tabs list. */
export function TabBar<T extends string>(props: TabBarProps<T>) {
  return (
    <Tabs
      accessibilityLabel={props.accessibilityLabel}
      class={`flex-row items-center gap-0.5 ${props.class ?? ''}`}
    >
      <Each of={props.options} key={(option) => option.value}>
        {(option) => (
          <Tab
            selected={props.value === option().value}
            onPress={() => props.onChange(option().value)}
            class="rounded-(--radius) px-1.5 py-1 text-muted-foreground transition-colors hover:bg-accent selected:bg-muted selected:text-foreground active:opacity-80 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring"
          >
            <Text class="text-xs">{option().label}</Text>
          </Tab>
        )}
      </Each>
    </Tabs>
  );
}

export interface TextInputProps {
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  onSubmit?: (text: string) => void;
  accessibilityLabel?: string;
  testID?: string;
  class?: string;
}

export function TextInput(props: TextInputProps) {
  return (
    <Input
      value={props.value}
      onChange={(event) => props.onChange(event.value)}
      onSubmit={(event) => props.onSubmit?.(event.text)}
      placeholder={props.placeholder}
      accessibilityLabel={props.accessibilityLabel}
      testID={props.testID}
      class={`h-6 rounded-(--radius) border border-input bg-background px-2 text-xs text-foreground transition-colors placeholder:text-muted-foreground hover:bg-accent/50 focus:border-ring focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring ${props.class ?? ''}`}
    />
  );
}

export interface NumberFieldProps {
  value: number | null;
  onChange: (value: number) => void;
  placeholder?: string;
  onClear?: () => void;
  min?: number;
  max?: number;
  step?: number;
  accessibilityLabel: string;
  testID?: string;
  class?: string;
}

export function NumberField(props: NumberFieldProps) {
  return (
    <Input
      value={
        props.value === null || props.value === undefined
          ? ''
          : String(Math.round(props.value * 100) / 100)
      }
      onChange={(event) => {
        if (event.value.trim() === '' && props.onClear) {
          props.onClear();
          return;
        }

        const next = Number(event.value);

        if (Number.isFinite(next)) props.onChange(next);
      }}
      placeholder={props.placeholder}
      accessibilityLabel={props.accessibilityLabel}
      testID={props.testID}
      class={`h-6 flex-1 rounded-(--radius) border border-input bg-background px-2 text-right text-xs text-foreground tabular-nums transition-colors hover:bg-accent/50 focus:border-ring focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring ${props.class ?? ''}`}
    />
  );
}

export interface ToggleProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
  disabled?: boolean;
}

export function Toggle(props: ToggleProps) {
  return (
    <Switch
      checked={props.checked}
      disabled={props.disabled}
      onChange={(event) => props.onChange(event.checked)}
      class="flex-row items-center gap-2 transition-opacity hover:opacity-90 active:opacity-80 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
      trackClass="h-3.5 w-6 rounded-full bg-muted p-0.5 transition-colors hover:bg-accent checked:bg-primary disabled:opacity-40"
      thumbClass="size-2.5 rounded-full bg-background transition-transform checked:translate-x-2.5"
    >
      <Text class="text-xs text-foreground">{props.label}</Text>
    </Switch>
  );
}

export interface SegmentedProps<T extends string> {
  value: T;
  options: readonly { value: T; label: string }[];
  onChange: (value: T) => void;
  accessibilityLabel?: string;
  class?: string;
}

export function Segmented<T extends string>(props: SegmentedProps<T>) {
  return (
    <ToggleGroup
      axis="horizontal"
      class={`flex-row rounded-(--radius) border border-border bg-muted p-0.5 ${props.class ?? ''}`}
    >
      <Each of={props.options} key={(option) => option.value}>
        {(option) => (
          <BaseToggle
            pressed={props.value === option().value}
            onChange={() => props.onChange(option().value)}
            accessibilityLabel={option().label}
            class="h-5 flex-1 flex-row items-center justify-center rounded-sm px-1.5 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground aria-pressed:bg-background aria-pressed:text-foreground aria-pressed:shadow-sm active:opacity-80 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring"
          >
            <Text class="text-xs">{option().label}</Text>
          </BaseToggle>
        )}
      </Each>
    </ToggleGroup>
  );
}

export interface SelectFieldProps<T extends string> {
  value: T;
  items: readonly { value: T; label: string }[];
  onChange: (value: T) => void;
  accessibilityLabel: string;
  class?: string;
}

export function SelectField<T extends string>(props: SelectFieldProps<T>) {
  const title = () => props.items.find((item) => item.value === props.value)?.label ?? props.value;

  return (
    <Select
      items={props.items.map((item) => ({ value: item.value, title: item.label }))}
      value={props.value}
      onChange={(event) => {
        const next = event.value;

        if (next !== null) props.onChange(next as T);
      }}
      accessibilityLabel={props.accessibilityLabel}
      popupClass="rounded-(--radius) border border-border bg-popover p-1 shadow-lg"
      itemClass="rounded-sm px-2 py-1 text-xs text-popover-foreground transition-colors hover:bg-accent focus:bg-accent selected:bg-muted"
      trigger={
        <View
          class={`h-6 flex-row items-center justify-between gap-1 rounded-(--radius) border border-input bg-background px-2 transition-colors hover:bg-accent active:opacity-90 ${props.class ?? ''}`}
        >
          <Text class="text-xs text-foreground">{title()}</Text>
          <Icon icon={ChevronDown} size={12} class="text-muted-foreground" />
        </View>
      }
    />
  );
}

export interface SpinnerProps {
  size?: number;
  class?: string;
}

/** A spinning loader for work in progress; still under reduced motion. */
export function Spinner(props: SpinnerProps) {
  return (
    <Icon
      icon={LoaderCircle}
      size={props.size ?? 14}
      class={`animate-spin motion-reduce:animate-none ${props.class ?? ''}`}
    />
  );
}
