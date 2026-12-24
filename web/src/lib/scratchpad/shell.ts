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
