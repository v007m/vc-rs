import { entry, type HelpGroup } from './entry.ts';

/** The Agents space (D764). */
export const agentsTopics: HelpGroup = {
  id: 'agents',
  title: 'Agents',
  entries: [
    entry(
      'Waiting for you',
      'Requests from AI agents that need your answer, with their Arguments. Approve once, Always allow on a profile (Save rule and approve, or Approve this once where no rule can cover it), or Deny.',
      'Rail → Agents, or ⌘4. Agents sidebar → Activity.',
    ),
    entry(
      'Connect an agent',
      'How to connect Claude Code, Cursor, another MCP client, or one over HTTP: the MCP URL, the agent token (Show token) and the config to copy.',
      'Agents → Activity → Connect an agent. Pick the agent, then Copy.',
    ),
    entry(
      'Activity',
      'A log of what agents did, with the arguments and the result each call returned. Filter by agent or by text.',
      'Agents → Activity, under Connect an agent.',
    ),
    entry(
      'Usage',
      'Calls per day for each agent over 7, 30 or 90 days, then the totals By agent and the tools each agent used.',
      'Agents sidebar → Usage.',
    ),
  ],
};

/** The Settings space (D764). */
export const settingsTopics: HelpGroup = {
  id: 'settings',
  title: 'Settings',
  entries: [
    entry(
      'Project and You only',
      'Project settings live in vibranium.config.yaml and are shared in git. Your settings are only yours, on this machine.',
      'The Settings scope switch in the top bar.',
    ),
    entry(
      'Config',
      'Pick a profile to see its Effective settings and where each value comes from, then edit the project config: General, Profiles and Variables. Each change is shown before it is saved.',
      'Rail → Settings, or ⌘,. Settings sidebar → Config.',
    ),
    entry(
      'Secrets',
      'The secrets the project declares in .env.schema. Check secrets tells you which ones have a value, without showing it. Add or remove a name.',
      'Settings → Config → Secrets.',
    ),
    entry(
      'Auth',
      'The project’s auths. Test fetches one auth’s credentials now and shows what they fill in and how long they last.',
      'Settings → Config → Auth.',
    ),
    entry(
      'Alerts',
      'The rules that say which results send a notice, and to which channels. Send a test alert checks every channel.',
      'Settings sidebar → Alerts.',
    ),
    entry(
      'Plugins',
      'The installed plugins, what each asks to reach, what you granted, and whether it is ready. Add a plugin, or Remove one.',
      'Settings sidebar → Plugins.',
    ),
    entry(
      'Your settings',
      'Settings only you use, such as your default profile, kept in your own config file. Set, Undo or Remove a key, then Preview and save.',
      'Settings sidebar → You only → Your settings.',
    ),
    entry(
      'Scratch Pad secrets',
      'In the Scratch Pad, the secrets kept in your OS keychain, by name, with whether a value is stored; no value is ever shown. Replace… or New secret… stores a value from a password field; Delete removes one; Remove all Scratch Pad secrets… asks first. A name a saved request uses stays declared.',
      'Settings → You only → Your settings, in the Scratch Pad.',
    ),
    entry(
      'Appearance',
      'Theme, accent colour, density and Reduce motion. Saved in this browser and applied at once.',
      'Settings sidebar → This app → Appearance, or the command palette.',
    ),
  ],
};
