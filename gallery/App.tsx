import { mount, signal, Text, View } from 'nsh';
import { Button } from 'nsh/base';
import { Window } from 'nsh/desktop';

function App() {
  const count = signal(0);
  return (
    <View class="flex-1 items-center justify-center gap-4 bg-background">
      <Text class="text-foreground">Count: {count()}</Text>
      <Button
        onPress={() => count.update((c) => c + 1)}
        class="rounded-(--radius) bg-primary px-5 py-3 active:opacity-90"
      >
        <Text class="text-primary-foreground">Tap</Text>
      </Button>
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
