// The app's one icon component: every glyph comes from the Lucide set through
// nsh-icon, at the compact size scale, tinted by the surrounding text color.
import { Icon as NshIcon } from 'nsh-icon';

export interface IconProps {
  icon: string;
  size?: number;
  label?: string;
  class?: string;
}

export function Icon(props: IconProps) {
  return (
    <NshIcon icon={props.icon} size={props.size ?? 14} label={props.label} class={props.class} />
  );
}
