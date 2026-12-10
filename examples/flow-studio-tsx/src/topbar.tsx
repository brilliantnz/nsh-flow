// The window's own title bar and the studio's command strip.
import { colorScheme, setColorScheme, Text, View } from 'nsh';
import { titleBar } from 'nsh/desktop';
import {
  Boxes,
  CornerDownRight,
  Maximize2,
  Moon,
  Palette as PaletteIcon,
  Play,
  RotateCcw,
  Save,
  Sparkles,
  Square,
  Sun,
  Workflow,
} from 'nsh-icon-lucide';
import { runOrder, runStatus, runStep, startRun, stepRun, stopRun } from './run';
import {
  captureSnapshot,
  fitGraph,
  groupSelected,
  inspectorTab,
  resetGraph,
  selectionText,
} from './state';
import { Badge, Icon, IconButton } from './ui';

export function TopBar() {
  return (
    <View
      desktop={{ windowDrag: true }}
      class="h-9 shrink-0 flex-row items-center gap-2 border-b border-border bg-card"
      style={{ paddingLeft: titleBar().left + 8, paddingRight: titleBar().right + 8 }}
    >
      <View class="flex-row items-center gap-1.5">
        <View class="size-5 items-center justify-center rounded-sm bg-primary">
          <Icon icon={Workflow} size={13} class="text-primary-foreground" />
        </View>
        <Text class="text-xs font-semibold text-foreground">Flow Studio</Text>
        <Badge label="TSX" />
      </View>
      <Text class="text-xs text-muted-foreground">untitled.flow</Text>

      <View class="flex-1" />

      <View class="flex-row items-center gap-1" desktop={{ windowDrag: false }}>
        <IconButton
          icon={Play}
          label="Run simulation"
          variant={runStatus() === 'running' ? 'primary' : 'default'}
          onPress={() => startRun()}
        />
        <IconButton icon={CornerDownRight} label="Step simulation" onPress={() => stepRun()} />
        <IconButton
          icon={Square}
          label="Stop simulation"
          disabled={runStatus() === 'idle'}
          onPress={() => stopRun()}
        />
        <Text class="w-12 text-xs text-muted-foreground tabular-nums">
          {runStatus() === 'idle' ? 'idle' : `${runStep()}/${runOrder().length}`}
        </Text>
      </View>

      <View class="h-4 w-px bg-border" />

      <View class="flex-row items-center gap-1" desktop={{ windowDrag: false }}>
        <IconButton icon={Boxes} label="Group selected nodes" onPress={groupSelected} />
        <IconButton icon={Maximize2} label="Fit graph" onPress={fitGraph} />
        <IconButton icon={Save} label="Capture snapshot" onPress={captureSnapshot} />
        <IconButton icon={RotateCcw} label="Reset graph" onPress={resetGraph} />
        <IconButton
          icon={colorScheme() === 'dark' ? Sun : Moon}
          label="Toggle dark mode"
          onPress={() => setColorScheme(colorScheme() === 'dark' ? 'light' : 'dark')}
        />
        <IconButton
          icon={PaletteIcon}
          label="Theme lab"
          onPress={() => inspectorTab.set('theme')}
        />
        <IconButton
          icon={Sparkles}
          label="Capability demos"
          onPress={() => inspectorTab.set('demos')}
        />
      </View>

      <View class="h-4 w-px bg-border" />

      <Text class="text-xs text-muted-foreground">{selectionText()}</Text>
    </View>
  );
}
