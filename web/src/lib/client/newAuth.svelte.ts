import { Code, ConnectError, type Client } from '@connectrpc/connect';
import type { EngineService } from '#lib/gen/vibranium/engine/v1/engine_pb.ts';
import { CONFIG_PATH, wireEdits, type PointerEdit } from '#lib/settings/configEdits.ts';
import { AUTH_KINDS, authEdits, words, type AuthField, type AuthKindId } from './authKinds.ts';
import { idsOf, parseShape } from './configShape.ts';
import {
  secretNameProblem,
  secretRef,
  upperSnake,
  type Secret,
  type SecretSink,
} from './secretSink.ts';

/** What New auth asks of the engine: the config with its digest, and one guarded edit. */
export interface AuthConfigPort {
  read(): Promise<{ text: string; digest: string }>;
  /** Applies the edits without writing, so one that does not fit fails before any secret is kept. */
  preview(edits: readonly PointerEdit[], digest: string): Promise<void>;
  write(edits: readonly PointerEdit[], digest: string): Promise<void>;
}

/** The port over ReadFile and a guarded EditFile of `vibranium.config.yaml`, previewed or written. */
export function authConfigPort(
  client: Pick<Client<typeof EngineService>, 'readFile' | 'editFile'>,
): AuthConfigPort {
  return {
    async read() {
      const { text, digest } = await client.readFile({ path: CONFIG_PATH });
      return { text, digest };
    },
    async preview(edits, digest) {
      await client.editFile({ path: CONFIG_PATH, digest, edits: wireEdits(edits), write: false });
    },
    async write(edits, digest) {
      await client.editFile({ path: CONFIG_PATH, digest, edits: wireEdits(edits), write: true });
    },
  };
}

/** What the Client needs to lock a value or add an auth: the workspace's sink and its config. */
export type ClientSecrets = Readonly<{ sink: SecretSink; config: AuthConfigPort }>;

/** An auth ID: a camelCase word, as every ID is. */
const AUTH_ID = /^[a-z][A-Za-z0-9]*$/;

/** The secret name a field suggests: `<ID>_<FIELD>`, without the field when the ID ends in it. */
export function suggestedName(id: string, key: string): string {
  const [base, field] = [upperSnake(id), upperSnake(key)];
  if (base === '') return field;
  return base === field || base.endsWith(`_${field}`) ? base : `${base}_${field}`;
}

/**
 * The New auth form (D1726): a type from [`AUTH_KINDS`], an ID, and its fields. A secret field
 * holds a name, and in the Scratch Pad its value too; only the sink ever gets the value.
 */
export class NewAuth {
  kind: AuthKindId = $state('bearer');
  id = $state('');
  /** Each field's text by key; a secret field's value lives here only until it is kept. */
  values: Record<string, string> = $state({});
  /** Each secret field's name by key, when one was typed over the suggestion. */
  names: Record<string, string> = $state({});
  saving = $state(false);
  /** Whether the config has been read, so the IDs it holds are known. */
  loaded = $state(false);
  error: string | undefined = $state();
  readonly fields = $derived<readonly AuthField[]>(AUTH_KINDS[this.kind].fields);
  /** The names this form has kept already, so trying again neither refuses nor asks for them. */
  #kept: readonly string[] = $state([]);
  /** Every ID the config holds, of any kind (V2001). */
  #ids: readonly string[] = $state([]);
  readonly #secrets: ClientSecrets;

  constructor(secrets: ClientSecrets) {
    this.#secrets = secrets;
  }

  /** Reads the config for the IDs it holds; Add waits for it. */
  async open(): Promise<void> {
    try {
      const shape = parseShape((await this.#secrets.config.read()).text);
      this.#ids = shape === undefined ? [] : [...idsOf(shape)];
      this.loaded = true;
    } catch (error) {
      this.error = failure(error);
    }
  }

  get holds() {
    return this.#secrets.sink.holds;
  }

  /** The secret name field `key` suggests. */
  suggestion(key: string): string {
    return suggestedName(this.id.trim(), key);
  }

  /**
   * The secret name field `key` writes: the one typed, else the suggestion. In a project an
   * optional secret has none until one is typed, so it is left out unless asked for (D1846).
   */
  nameOf(key: string): string {
    const typed = this.names[key];
    if (typed !== undefined) return typed.trim();
    const optional = this.fields.some((field) => field.key === key && field.optional);
    return optional && this.holds === 'names' ? '' : this.suggestion(key);
  }

  /** Why the form cannot be written yet, or undefined when it can. */
  get problem(): string | undefined {
    if (!this.loaded) return 'Reading the config…';
    if (!AUTH_ID.test(this.id.trim())) return 'Give the auth a camelCase ID, such as shopToken.';
    const missing = this.fields.find((field) => !field.optional && !this.#filled(field));
    if (missing) return `Fill in ${missing.label}.`;
    return this.#idProblem(this.#ids) ?? this.#patternProblem() ?? this.#nameProblem([]);
  }

  /** Why an ID the auth adds is taken in the config: its own, or its client certificate's. */
  #idProblem(ids: readonly string[]): string | undefined {
    const { auth, client } = AUTH_KINDS[this.kind].build(this.id.trim(), this.kind, {});
    const taken = [auth.id, client?.id].find((id) => typeof id === 'string' && ids.includes(id));
    return taken === undefined ? undefined : `The config has an ID ${String(taken)} already.`;
  }

  /** Why a field written as text does not fit its type (V2316); a `${…}` is checked when sent. */
  #patternProblem(): string | undefined {
    const bad = this.fields.find(({ key, pattern }) => {
      const text = (this.values[key] ?? '').trim();
      return pattern && !text.includes('${') && !pattern.test.test(text);
    });
    return bad?.pattern ? `${bad.label} ${bad.pattern.says}.` : undefined;
  }

  #filled(field: AuthField): boolean {
    if (field.choices) return true;
    const typed = (this.values[field.key] ?? '').trim() !== '';
    if (!field.secret) return typed;
    const name = this.nameOf(field.key);
    return this.holds === 'names' ? name !== '' : typed || this.#kept.includes(name);
  }

  /** The secrets the form keeps: each secret field filled in, with its name. */
  #secretsOf(): Secret[] {
    return this.fields
      .filter((field) => field.secret && this.#filled(field))
      .map((field) => ({ name: this.nameOf(field.key), value: this.values[field.key] ?? '' }));
  }

  /** Why a secret's name is bad, given the names in use; undefined when none is. */
  #nameProblem(taken: readonly string[]): string | undefined {
    const names = this.#secretsOf().map(({ name }) => name);
    const twice = names.find((name, at) => names.indexOf(name) !== at);
    if (twice) return `Two fields name the secret ${twice}.`;
    for (const name of names) {
      const problem = secretNameProblem(name, taken, this.holds);
      if (problem) return problem;
    }
    return undefined;
  }

  /** Each field as the file writes it; a secret as its reference, never its value. */
  #written(): Record<string, string | string[]> {
    const written: Record<string, string | string[]> = {};
    for (const field of this.fields) {
      const text = (this.values[field.key] ?? field.choices?.[0] ?? '').trim();
      if (!this.#filled(field)) continue;
      if (field.secret) written[field.key] = secretRef(this.nameOf(field.key));
      else written[field.key] = field.list ? words(text) : text;
    }
    return written;
  }

  /**
   * Keeps the secrets, then adds the auth by one guarded edit; gives back its ID and what was
   * done, or nothing when it failed (`error` says why, naming no value).
   */
  async create(): Promise<{ id: string; said: string } | undefined> {
    if (this.problem || this.saving) return undefined;
    this.saving = true;
    try {
      return await this.#create();
    } catch (error) {
      const kept = this.#kept.length
        ? ` ${this.#kept.join(', ')} kept; try again to add the auth.`
        : '';
      this.error = `${failure(error)}${kept}`;
      return undefined;
    } finally {
      this.saving = false;
    }
  }

  async #create(): Promise<{ id: string; said: string } | undefined> {
    const { sink, config } = this.#secrets;
    const taken = (await sink.names()).filter((name) => !this.#kept.includes(name));
    this.error = this.#nameProblem(taken);
    if (this.error) return undefined;
    const planned = await this.#plan();
    if (!planned) return undefined;
    const fresh = this.#secretsOf().filter(
      ({ name, value }) => value || !this.#kept.includes(name),
    );
    const kept = (name: string) => (this.#kept = [...this.#kept, name]);
    const said = fresh.length ? await sink.keep(fresh, kept) : '';
    this.#forgetSecrets();
    await config.write(planned.edits, planned.digest);
    this.#kept = [];
    const id = this.id.trim();
    return { id, said: `Added the auth ${id}. ${said}`.trim() };
  }

  /**
   * The edits over the config as it is now, previewed by the engine: every way they could not
   * fit is found before a secret is kept. Nothing when they cannot be made (`error` says why).
   */
  async #plan(): Promise<{ edits: PointerEdit[]; digest: string } | undefined> {
    const { text, digest } = await this.#secrets.config.read();
    const shape = parseShape(text);
    if (shape === undefined) {
      this.error = `${CONFIG_PATH} does not parse; fix it in the editor first.`;
      return undefined;
    }
    this.#ids = [...idsOf(shape)];
    this.error = this.#idProblem(this.#ids);
    const built = AUTH_KINDS[this.kind].build(this.id.trim(), this.kind, this.#written());
    const planned = this.error === undefined ? authEdits(built, shape) : undefined;
    if (planned && 'problem' in planned) this.error = planned.problem;
    if (!planned || 'problem' in planned) return undefined;
    await this.#secrets.config.preview(planned.edits, digest);
    return { edits: planned.edits, digest };
  }

  /** Switches to the type `kind`, forgetting the fields of the one before. */
  choose(kind: AuthKindId): void {
    this.kind = kind;
    this.names = {};
    this.clear();
  }

  /** Forgets the secret fields' values, keeping the rest for another try. */
  #forgetSecrets(): void {
    const secret = this.fields.filter((f) => f.secret).map((f) => f.key);
    this.values = Object.fromEntries(
      Object.entries(this.values).filter(([key]) => !secret.includes(key)),
    );
  }

  /** Forgets every value typed. */
  clear(): void {
    this.values = {};
  }
}

/** What a failed write says: the engine's words, or that the config changed meanwhile. */
function failure(error: unknown): string {
  const found = ConnectError.from(error);
  if (found.code === Code.Aborted || found.code === Code.AlreadyExists)
    return `${CONFIG_PATH} changed on disk meanwhile; try again.`;
  return found.rawMessage;
}
