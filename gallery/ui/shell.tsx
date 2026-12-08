import { Scroll, Text, View } from 'nsh';
import { Button } from 'nsh/base';
import { catalog, pageById } from '../catalog';
import { navigate, route } from '../router';
import { CanvasStage } from './canvas';
import { Demo } from './layout';

const NAV_CLASS =
  'w-full flex-row items-center justify-start rounded-(--radius) border px-2 py-1.5 transition-transform duration-150 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring active:scale-[0.97] active:opacity-90 motion-reduce:transition-none motion-reduce:active:scale-100';

// The active page, rebuilt when `route` changes; only one page is mounted.
function currentPage() {
  const Current = pageById(route()).page;

  return <Current />;
}

// The gallery's frame: a persistent sidebar built from `catalog` groups, and
// the active page taking the remaining space.
export function Shell() {
  return (
    <View class="flex-1 flex-row bg-background">
      <View
        role="navigation"
        accessibilityLabel="Gallery sections"
        class="w-56 flex-col border-r border-border bg-card"
      >
        <View class="px-4 pt-4 pb-2">
          <Text class="text-foreground text-lg font-semibold">NSH Flow</Text>
        </View>
        <Scroll class="flex-1" contentClass="gap-5 px-3 pb-6">
          <Each of={catalog} key={(group) => group.title}>
            {(group) => (
              <View class="gap-1">
                <Text class="px-2 pb-1 text-muted-foreground text-xs font-medium">
                  {group().title}
                </Text>
                <Each of={group().pages} key={(page) => page.id}>
                  {(page) => (
                    <Button
                      testID={`nav-${page().id}`}
                      selected={route() === page().id}
                      onPress={() => navigate(page().id)}
                      class={`${NAV_CLASS} ${
                        route() === page().id
                          ? 'border-primary bg-primary'
                          : 'border-transparent bg-transparent hover:bg-muted'
                      }`}
                    >
                      <Text
                        class={
                          route() === page().id
                            ? 'text-primary-foreground text-sm font-medium'
                            : 'text-foreground text-sm font-medium'
                        }
                      >
                        {page().label}
                      </Text>
                    </Button>
                  )}
                </Each>
              </View>
            )}
          </Each>
        </Scroll>
      </View>
      <View class="flex-1 min-w-0 min-h-0 flex-col gap-3 px-6 py-5">
        {/* The page's controls scroll in their own band, so a page that grows
            never squeezes the canvas below it. */}
        <Scroll class="max-h-[46%] shrink-0" contentClass="gap-3 pb-1">
          {currentPage()}
        </Scroll>
        {/* One canvas for the whole app: pages change around it, never it. */}
        <Demo class="flex-1 min-h-0">
          <CanvasStage />
        </Demo>
      </View>
    </View>
  );
}
