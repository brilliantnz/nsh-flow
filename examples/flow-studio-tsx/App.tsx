import { mount } from 'nsh';
import { Window } from 'nsh/desktop';
import { Shell } from './src/shell';

mount(() => (
  <Window id="main">
    <Shell />
  </Window>
));
