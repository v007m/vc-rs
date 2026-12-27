import { Code, ConnectError, type Client } from '@connectrpc/connect';
import type { EngineService } from '#lib/gen/vibranium/engine/v1/engine_pb.ts';
import { CONFIG_PATH, varProblem, wireEdits, type PointerEdit } from '#lib/settings/configEdits.ts';
import { editedOf, type Edited } from '#lib/settings/configForm.svelte.ts';
import { addColumn, addVar, gridEdits, gridOf, gridProblem, type EnvGrid } from './envGrid.ts';

/** What Manage environments asks of the engine: the grid with its file's digest, and a write. */
export interface EnvFilesPort {
  open(): Promise<{ grid: EnvGrid; digest: string }>;
  save(edits: readonly PointerEdit[], digest: string): Promise<Edited>;
}

type FilesClient = Pick<
  Client<typeof EngineService>,
  'getProject' | 'explainConfig' | 'readFile' | 'editFile'
>;

/** The port over GetProject, ExplainConfig under every profile, ReadFile and a guarded EditFile. */
export function envFilesPort(client: FilesClient): EnvFilesPort {
  return {
    async open() {
      const { profiles } = await client.getProject({});
      const [explained, file] = await Promise.all([
        client.explainConfig({ profiles }),
        client.readFile({ path: CONFIG_PATH }),
      ]);
      return { grid: gridOf(profiles, explained.values), digest: file.digest };
    },
    async save(edits, digest) {
      const sent = { path: CONFIG_PATH, digest, edits: wireEdits(edits), write: true };
      return editedOf(await client.editFile(sent));
    },
  };
}

export type ManagerState = 'loading' | 'idle' | 'saving' | 'conflict';

/** The grid being edited: as read, as edited, and what the save did. */
export class EnvManager {
  draft: EnvGrid | undefined = $state();
  state: ManagerState = $state('loading');
  error: string | undefined = $state();
  saved: Edited | undefined = $state();
  #base: EnvGrid | undefined = $state.raw();
  #digest = '';
  readonly edits = $derived(this.#base && this.draft ? gridEdits(this.#base, this.draft) : []);
  readonly problem = $derived(
    this.#base && this.draft ? gridProblem(this.#base, this.draft) : undefined,
  );
  readonly #port: EnvFilesPort;

  constructor(port: EnvFilesPort) {
    this.#port = port;
  }

  /** Reads the config again, dropping any edits. */
  async open(): Promise<void> {
    this.state = 'loading';
    this.saved = undefined;
    try {
      const { grid, digest } = await this.#port.open();
      this.#digest = digest;
      this.#base = grid;
      this.draft = { ...grid, cells: { ...grid.cells } };
      this.error = undefined;
    } catch (error) {
      this.error = ConnectError.from(error).rawMessage;
    } finally {
      this.state = 'idle';
    }
  }

  addEnvironment(): void {
    if (this.draft) this.draft = addColumn(this.draft);
  }

  /** Names the environment in column `key` (a rename, or a new one's name). */
  rename(key: string, id: string): void {
    if (!this.draft) return;
    const columns = this.draft.columns.map((c) => (c.key === key ? { ...c, id: id.trim() } : c));
    this.draft = { ...this.draft, columns };
  }

  /** Adds a variable row; gives back why it cannot when it cannot. */
  addVariable(name: string): string | undefined {
    if (!this.draft) return undefined;
    const problem = varProblem(name, Object.fromEntries(this.draft.vars.map((n) => [n, ''])));
    if (problem === undefined) this.draft = addVar(this.draft, name);
    return problem;
  }

  /** Writes the edits over the digest read; true once written. */
  async save(): Promise<boolean> {
    if (this.problem || this.edits.length === 0) return false;
    this.state = 'saving';
    try {
      const saved = await this.#port.save(this.edits, this.#digest);
      // Read the file back: a new environment now has its place there, and a rename its pointer.
      await this.open();
      this.saved = saved;
      return true;
    } catch (error) {
      const failure = ConnectError.from(error);
      const raced = failure.code === Code.Aborted || failure.code === Code.AlreadyExists;
      this.error = raced ? undefined : failure.rawMessage;
      this.state = raced ? 'conflict' : 'idle';
      return false;
    }
  }
}
