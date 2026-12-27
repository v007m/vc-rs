import type { PlainRoute } from './spaces.ts';

/**
 * What each screen is for, in one line (D763): the palette shows it beside the screen's name.
 * Every view of `spaces` has one; spaces.ts stays a list of routes and titles.
 */
export const screenCaptions: Readonly<Partial<Record<PlainRoute, string>>> = {
  '/client': 'Send HTTP, SSE and WebSocket requests, and save one as an api or test',
  '/tests': "Find, filter and run the project's tests",
  '/tests/flows': 'Flow tests: edit the steps that call apis in order, and run one',
  '/tests/editor': 'Edit test, api and load files, checked as you type',
  '/runs/overview': 'Pass rate, flaky and slow tests, api coverage and skips ending soon',
  '/runs': 'Every stored run: filter them, compare two, or run one again',
  '/runs/load': 'Start a load scenario and watch its charts while it runs',
  '/runs/schedules': 'Runs that start on a timetable, and their history',
  '/agents': 'Approve what agents ask for, connect an agent, see what agents did',
  '/agents/usage': 'How much each agent used the tools, over 7, 30 or 90 days',
  '/settings': "The project's profiles, variables, secrets and auth",
  '/settings/alerts': 'Which run results send a notice, and a test send',
  '/settings/plugins': 'The installed plugins, and what each one may reach',
  '/settings/user': 'Your own settings for every project on this machine',
  '/settings/appearance': 'Theme, accent colour, density and motion of this app',
  '/settings/help': 'Every screen, control and shortcut, explained',
};
