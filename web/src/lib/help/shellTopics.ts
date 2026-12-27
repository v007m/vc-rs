import { entry, type HelpGroup } from './entry.ts';

/** The frame around every screen (D764). */
export const shellTopics: HelpGroup = {
  id: 'shell',
  title: 'Around every screen',
  entries: [
    entry(
      'Rail',
      'The column of space icons on the far left: Client, Tests, Runs, Agents and Settings.',
      'Click an icon, or press ⌘1 to ⌘4 and ⌘, (Ctrl on Windows and Linux). Hold ⌘ to see the keys.',
    ),
    entry(
      'Sidebar',
      'The views of the current space, in sections you can fold. The app remembers which ones you folded.',
      'Click a section heading to fold it. Hide sidebar and Show sidebar toggle it; on a narrow window it opens as a drawer.',
    ),
    entry(
      'Top bar',
      'The screen title, the run status, the screen’s main action, the Env pill and the search field.',
      'Always at the top of the screen.',
    ),
    entry(
      'Env pill',
      'Shows the profiles this session uses: the main one, then any layers stacked on it (dev + euWest), red on a prod profile. Its popover finds and picks a profile, lists the active vars with the layer each comes from (secrets masked), adds or removes layers, links the Globals in Your settings and explains the merged config. Manage environments… edits every variable in every environment as a grid, and adds or renames environments. Runs and requests use it unless you pick another.',
      'Click it, or ⌘E (Ctrl+E). Use profile in the command palette switches the main profile too.',
    ),
    entry(
      'Search or run… (command palette)',
      'Goes to any screen, runs tests, switches profile, theme, density or motion, and finds files by name.',
      'Click Search or run… in the top bar, or press ⌘K. Type to narrow, use the arrow keys, then Enter.',
    ),
    entry(
      'Status line',
      'The bottom strip: the vc version, the project, the git branch and the result of vc check.',
      'Always at the bottom of the screen.',
    ),
    entry(
      'Notices (toasts)',
      'Short messages after a save, a finished run or an error. Some offer an action such as Open.',
      'They appear at the bottom and leave on their own after a few seconds.',
    ),
    entry(
      'Get started',
      'Shown when the folder has no vibranium.config.yaml. Set up this folder writes one for you; Try the demo previews a sample project, then writes it here.',
      'Opens on Tests, Runs, Agents and Settings until the folder has a config. The Client, Your settings, Appearance and Help work without one.',
    ),
    entry(
      'Help',
      'This page: every screen, control and shortcut, with a filter.',
      'Settings → This app → Help, the command palette, or press ? when you are not typing in a field.',
    ),
  ],
};

/** The keyboard shortcuts that work across the app (D764). */
export const keyTopics: HelpGroup = {
  id: 'keys',
  title: 'Keyboard shortcuts',
  entries: [
    entry('⌘K', 'Opens the command palette.', 'Anywhere. Ctrl+K on Windows and Linux.'),
    entry(
      '⌘1, ⌘2, ⌘3, ⌘4, ⌘,',
      'Go to Client, Tests, Runs, Agents and Settings.',
      'Anywhere. Hold ⌘ to show the keys on the rail.',
    ),
    entry('⌘R', 'Opens the Run dialog.', 'In the Runs space.'),
    entry('⌘↵', 'Sends the request.', 'In the Client, from the request.'),
    entry('⌘S', 'Saves the file, or the open request.', 'In the editor and the Client.'),
    entry(
      '⌥T, ⌥W, ⇧⌥T',
      'Open a new request tab, close the open one, open the last closed one again.',
      'In the Client in a browser; the desktop app uses ⌘T, ⌘W and ⇧⌘T.',
    ),
    entry(
      '⌥] and ⌥[, ⌥1 to ⌥9',
      'Go to the next or previous request tab, or to the tab at that place.',
      'In the Client in a browser; the desktop app uses ⌃Tab and ⌃⇧Tab for next and previous.',
    ),
    entry(
      '⌘L, ⌥⌘C',
      'Focus the URL; open or close the code panel.',
      'In the Client. Off a Mac, Ctrl+Alt+C works outside a text field, since AltGr sends Ctrl+Alt there.',
    ),
    entry(
      'F6 and Shift+F6',
      'Move focus to the next or previous region: rail, sidebar, top bar, the screen.',
      'Anywhere.',
    ),
    entry(
      'Arrow keys, Enter, Space',
      'Move through trees and lists, open a folder, open an item.',
      'In the sidebar trees and in result lists.',
    ),
    entry('Escape', 'Closes the palette, a menu, a dialog or the sidebar drawer.', 'Anywhere.'),
    entry(
      '?',
      'Opens this Help page.',
      'Anywhere, when you are not typing in a field or a dialog.',
    ),
  ],
};
