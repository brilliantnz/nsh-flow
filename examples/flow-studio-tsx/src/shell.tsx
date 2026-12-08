// The studio shell: title bar, three working columns, the wiretap, and the
// palette drag layer while a drag is active.
import { Overlay, Text, View } from 'nsh';
import { kindSpec } from './catalog';
import { Canvas } from './canvas';
import { Inspector } from './inspector';
import { Palette } from './palette';
import {
  canvasPageRect,
  dropPaletteDrag,
  movePaletteDrag,
  paletteDrag,
  themeEdgeWidth,
  themeGridGap,
  themeName,
  themeRadius,
} from './state';
import { applyTheme } from './theme';
import { TopBar } from './topbar';
import { Icon } from './ui';
import { Wiretap } from './wiretap';

// While a palette item is held, this layer takes the pointer moves and the
// release, so the drop point is known even outside the palette's frame. It is
// mounted only during the drag: a permanent layer would cover the canvas.
function PaletteDragLayer() {
  return (
    <If when={paletteDrag()}>
      {(drag) => (
        <Overlay>
          <View
            class="absolute inset-0"
            onMouseMove={(event) => movePaletteDrag(event.pagePosition)}
            onMouseUp={(event) => dropPaletteDrag(event.pagePosition)}
          >
            <View
              style={{
                position: 'absolute',
                left: canvasPageRect().x,
                top: canvasPageRect().y,
                width: canvasPageRect().width,
                height: canvasPageRect().height,
              }}
              class="border border-dashed border-primary/40 bg-primary/5"
            />
            <View
              style={{
                position: 'absolute',
                left: drag().point.x + 12,
                top: drag().point.y + 12,
              }}
            >
              <View class="flex-row items-center gap-1 rounded-(--radius) border border-primary bg-popover px-2 py-1 shadow-md">
                <Icon icon={kindSpec(drag().kind).icon} size={12} class="text-primary" />
                <Text class="text-xs text-popover-foreground">{kindSpec(drag().kind).label}</Text>
              </View>
            </View>
          </View>
        </Overlay>
      )}
    </If>
  );
}

export function Shell() {
  // A module-level setTheme runs before the app exists and is lost; the
  // shell applies the studio theme once the reactive runtime is up.
  applyTheme(themeName(), {
    radius: themeRadius(),
    edgeWidth: themeEdgeWidth(),
    gridGap: themeGridGap(),
  });

  return (
    <View class="flex-1 flex-col bg-background">
      <TopBar />
      <View class="min-h-0 flex-1 flex-row">
        <Palette />
        <Canvas />
        <Inspector />
      </View>
      <Wiretap />
      <PaletteDragLayer />
    </View>
  );
}
