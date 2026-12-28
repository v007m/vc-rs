import { ConnectError } from '@connectrpc/connect';
import {
  bodyProblem,
  checkEdits,
  checkProblem,
  editsBetween,
  formOf,
  maskedNotices,
  type AddedCheck,
  type ApiForm,
} from './apiForm.ts';
import { DefinitionDraft, type DraftPort } from './draft.svelte.ts';
import type { ApiDraft, ClientPort, ExplainedApi, WrittenDefinition } from './port.ts';
import { secretRef, StillDeclared, type SecretSink } from './secretSink.ts';

/** The lists of rows the form has. */
export type RowList = 'query' | 'headers';

function empty(): ApiForm {
  return {
    method: 'GET',
    path: '',
    query: [],
    headers: [],
    bodyMode: 'none',
    body: '',
    auth: '',
  };
}

/**
 * The open api as the Client edits it (D245): the form over the api as its file writes it, the
 * checks added for this request alone, and saving the form's edits back to the file. A call
 * sends both as a draft; nothing is written until a save, and a save never writes the checks.
 */
export class ApiRequest extends DefinitionDraft {
  explained: ExplainedApi | undefined = $state();
  form: ApiForm = $state(empty());
  checks: AddedCheck[] = $state([]);
  #base: ApiForm = $state(empty());
  readonly edits = $derived(
    this.written ? editsBetween(this.written.pointer, this.#base, this.form) : [],
  );
  readonly problem = $derived(bodyProblem(this.form));
  readonly notices = $derived(maskedNotices(this.#base, this.form));
  readonly #port: Pick<ClientPort, 'explainApi'>;
  /** The names a project's lock put in the form, declared only when it saves (D1861). */
  #pending: readonly string[] = [];
  #schema: SecretSink | undefined;

  constructor(port: DraftPort & Pick<ClientPort, 'explainApi'>, api: string) {
    super(port, api);
    this.#port = port;
  }

  /** What a call sends in place of the file: the form's edits, then the added checks. */
  get draft(): ApiDraft | undefined {
    const written = this.written;
    if (!written) return undefined;
    const added = checkEdits(written.pointer, written.node, this.checks);
    const edits = [...this.edits, ...added];
    return edits.length === 0 ? undefined : { path: written.path, digest: written.digest, edits };
  }

  /**
   * The lock's sink in a project (D1861): it declares nothing at once but notes each name for
   * the next save, so a tab closed, reverted or read again unsaved leaves `.env.schema` as it was.
   */
  deferred(sink: SecretSink): SecretSink {
    this.#schema = sink;
    const drop = (names: readonly string[]) => this.#pending.filter((n) => !names.includes(n));
    return {
      holds: sink.holds,
      names: () => sink.names(),
      keep: async (secrets) => {
        const names = secrets.map(({ name }) => name);
        this.#pending = [...drop(names), ...names];
        return `${names.join(', ')} goes into .env.schema when you save.`;
      },
      release: async (names) => {
        this.#pending = drop(names);
      },
    };
  }

  /**
   * Declares the pending names the edits still read, then saves; when the save fails, takes
   * them back out, so no bare declaration stops a run (V5114, D1857).
   */
  override async save(): Promise<void> {
    if (!this.written || this.problem !== undefined) return;
    const [sink, read] = [this.#schema, JSON.stringify(this.edits)];
    const names = this.#pending.filter((name) => read.includes(secretRef(name)));
    const declared: string[] = [];
    try {
      if (sink && names.length > 0)
        await sink.keep(
          names.map((name) => ({ name, value: '' })),
          (name) => declared.push(name),
        );
    } catch (error) {
      this.error = `${ConnectError.from(error).rawMessage}; nothing was saved.`;
      return;
    }
    this.saved = undefined;
    await super.save();
    if (this.saved) this.#pending = [];
    else if (sink && declared.length > 0)
      await sink.release(declared).catch((error: unknown) => {
        const stays =
          error instanceof StillDeclared
            ? error.message
            : `${declared.join(', ')} stays declared in .env.schema with no value: remove it in Settings › Secrets.`;
        this.error = this.error ? `${this.error} ${stays}` : stays;
      });
  }

  /** The form starts from the api as written; the added checks stay. */
  protected async opened(written: WrittenDefinition): Promise<void> {
    this.#pending = [];
    this.explained = await this.#port.explainApi(this.id, []);
    this.#base = formOf(written.node);
    this.form = formOf(written.node);
  }

  /** Explains the request as a call with `vars` sends it now: the draft in place of the file. */
  async explain(vars: readonly string[]): Promise<void> {
    this.explained = await this.#port.explainApi(this.id, vars, this.draft);
  }

  discard(): void {
    this.#pending = [];
    this.form = structuredClone($state.snapshot(this.#base));
  }

  addRow(list: RowList): void {
    this.form[list].push({ name: '', value: '', on: true });
  }

  removeRow(list: RowList, at: number): void {
    this.form[list].splice(at, 1);
  }

  /** Adds a check for this request; gives back why it cannot when it cannot. */
  addCheck(check: AddedCheck): string | undefined {
    const problem = checkProblem(check);
    if (problem === undefined) this.checks.push(check);
    return problem;
  }

  removeCheck(at: number): void {
    this.checks.splice(at, 1);
  }
}
