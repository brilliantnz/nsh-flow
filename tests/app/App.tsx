// The browsable entry mounts the gallery-style shell. Tests open fixtures
// directly (each fixture entry mounts its own root); this entry is for
// looking around. Opening it shows the main fixture, the shell's default.
import { mount } from 'nsh';
import { Window } from 'nsh/desktop';
import { Shell } from './shell';

mount(() => (
  <Window id="main">
    <Shell />
  </Window>
));
