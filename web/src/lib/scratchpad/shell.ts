import { Code, ConnectError, type Client } from '@connectrpc/connect';
import { ShellAction, type EngineService } from '#lib/gen/vibranium/engine/v1/engine_pb.ts';

/** What a page button may ask the desktop shell to show (D1687). */
export type ShellAsk = 'open-project' | 'new-project' | 'scratchpad' | { recent: number };

/** Asks the shell; resolves to why it could not, or undefined once the shell has the request. */
export type ShellPort = (ask: ShellAsk, thenView?: string) => Promise<string | undefined>;

const actions = {
  'open-project': ShellAction.OPEN_PROJECT,
  'new-project': ShellAction.NEW_PROJECT,
  scratchpad: ShellAction.OPEN_SCRATCHPAD,
} as const;

/**
 * `RequestShell` over the engine client. The page never sends a path: a recent project is its
 * index in `GetProject.recent`, and the shell shows its own picker or confirm before it acts.
 */
export function shellPort(engine: Pick<Client<typeof EngineService>, 'requestShell'>): ShellPort {
  return async (ask, thenView) => {
    const request =
      typeof ask === 'string'
        ? { action: actions[ask] }
        : { action: ShellAction.OPEN_RECENT, recent: ask.recent };
    try {
      await engine.requestShell({ ...request, thenView });
      return undefined;
    } catch (error) {
      const failed = ConnectError.from(error);
      return failed.code === Code.Unimplemented
        ? 'Only the desktop app can open a project from here.'
        : failed.rawMessage;
    }
  };
}

/** What the Client's workspace switcher lists (D1692, D1712). */
export type WorkspaceItem = Readonly<{
  id: string;
  label: string;
  meta?: string;
  disabled?: boolean;
}>;

/**
 * The switcher's items: in the desktop the Scratch Pad, the recent projects, then Open and New
 * project (each through `RequestShell`); in a browser, which cannot switch, how to open one.
 */
export function workspaceItems(
  status: Readonly<{
    scratchpad: boolean;
    shell: 'browser' | 'desktop';
    recent: readonly Readonly<{ name: string; path: string }>[];
  }>,
): WorkspaceItem[] {
  if (status.shell === 'browser') return [{ id: 'how', label: 'How to open a project…' }];
  const recent = status.recent.map((project, at) => ({
    id: `recent:${at}`,
    label: project.name,
    meta: project.path,
  }));
  return [
    { id: 'scratchpad', label: 'Scratch Pad', meta: 'no project', disabled: status.scratchpad },
    ...recent,
    { id: 'open-project', label: 'Open project…', meta: '⌘O' },
    { id: 'new-project', label: 'New project…' },
  ];
}

/** The shell request an item picks, or undefined for one the page answers itself. */
export function workspaceAsk(id: string): ShellAsk | undefined {
  if (id === 'scratchpad' || id === 'open-project' || id === 'new-project') return id;
  const recent = /^recent:(\d+)$/.exec(id);
  return recent ? { recent: Number(recent[1]) } : undefined;
}
