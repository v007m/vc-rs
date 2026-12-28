import { Code, ConnectError, type Client } from '@connectrpc/connect';
import type { EngineService } from '#lib/gen/vibranium/engine/v1/engine_pb.ts';
import { CONFIG_PATH, wireEdits, type PointerEdit } from '#lib/settings/configEdits.ts';
import { AUTH_KINDS, authEdits, words, type AuthField, type AuthKindId } from './authKinds.ts';
import { idsOf, parseShape } from './configShape.ts';
import {
  secretNameProblem,
  secretRef,
  StillDeclared,
  upperSnake,
  type Secret,
  type SecretSink,
} from './secretSink.ts';

/** The config file the engine also reads when the project has no `vibranium.config.yaml`. */
export const JSON_CONFIG = 'vibranium.config.json';

/** The project's config as read: which file, its text and its digest. */
export type ConfigFile = Readonly<{ path: string; text: string; digest: string }>;

/** What New auth asks of the engine: the config with its digest, and one guarded edit. */
export interface AuthConfigPort {
  /** `vibranium.config.yaml`, else `vibranium.config.json` when only that one is there. */
  read(): Promise<ConfigFile>;
  /**
   * Applies the edits without writing, so one that does not fit fails before any secret is kept;
   * the compile guard reads `.env.schema` with `declaring`, the names kept next (D1850).
   */
  preview(
    edits: readonly PointerEdit[],
    digest: string,
    declaring: readonly string[],
  ): Promise<void>;
  write(edits: readonly PointerEdit[], digest: string): Promise<void>;
}

/** The port over ReadFile and a guarded EditFile of `vibranium.config.yaml`, previewed or written. */
export function authConfigPort(
  client: Pick<Client<typeof EngineService>, 'readFile' | 'editFile'>,
): AuthConfigPort {
  return {
    async read() {
      const opened = async (path: string): Promise<ConfigFile> => {
        const { text, digest } = await client.readFile({ path });
        return { path, text, digest };
      };
      return opened(CONFIG_PATH).catch((error: unknown) => {
        if (ConnectError.from(error).code !== Code.NotFound) throw error;
        return opened(JSON_CONFIG);
      });
    },
    async preview(edits, digest, declaring) {
      const wired = {
        path: CONFIG_PATH,
        digest,
        edits: wireEdits(edits),
        declaring: [...declaring],
      };
      await client.editFile({ ...wired, write: false });
    },
    async write(edits, digest) {
      await client.editFile({ path: CONFIG_PATH, digest, edits: wireEdits(edits), write: true });
    },
  };
}

/** What the Client needs to lock a value or add an auth: the workspace's sink and its config. */
export type ClientSecrets = Readonly<{ sink: SecretSink; config: AuthConfigPort }>;

/** Why New auth… does not add to a JSON config: the engine's pointer edits need block YAML. */
const JSON_NOTE = `This project’s config is ${JSON_CONFIG}; New auth… adds to ${CONFIG_PATH} only, so add the auth in the editor.`;

/**
 * The form as typed. `create` works on a copy taken when it starts, so nothing typed or cleared
 * meanwhile changes what is kept or written.
 */
type Form = Readonly<{
  kind: AuthKindId;
  id: string;
  values: Readonly<Record<string, string>>;
  names: Readonly<Record<string, string>>;
}>;

/** The fields of the type `kind`, in order. */
function fieldsOf(kind: AuthKindId): readonly AuthField[] {
  return AUTH_KINDS[kind].fields;
}

/** An auth ID: a camelCase word, as every ID is. */
const AUTH_ID = /^[a-z][A-Za-z0-9]*$/;
/** The one word an `auth` key takes that is no auth's ID (syntax reference). */
const NO_AUTH = 'none';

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
  readonly fields = $derived(fieldsOf(this.kind));
  /** Why New auth… cannot add to this project's config at all; undefined when it can. */
  unsupported: string | undefined = $state();
  /** Every ID the config holds, of any kind (V2001). */
  #ids: readonly string[] = $state([]);
  /** The names the sink holds, read on open and again when adding (D1856). */
  #stored: readonly string[] = $state([]);
  readonly #secrets: ClientSecrets;

  constructor(secrets: ClientSecrets) {
    this.#secrets = secrets;
  }

  /** Reads the config for the IDs it holds; Add waits for it. */
  async open(): Promise<void> {
    try {
      const { path, text } = await this.#secrets.config.read();
      if (path !== CONFIG_PATH) {
        this.unsupported = JSON_NOTE;
        return;
      }
      const shape = parseShape(text);
      this.#ids = shape === undefined ? [] : [...idsOf(shape)];
      this.#stored = await this.#secrets.sink.names();
      this.loaded = true;
    } catch (error) {
      this.error = failure(error);
    }
  }

  get holds() {
    return this.#secrets.sink.holds;
  }

  /**
   * Whether the Scratch Pad holds field `key`'s secret already: left empty, the auth uses it,
   * and a value typed is refused rather than replacing it unseen (D1843, D1856).
   */
  isStored(key: string): boolean {
    return this.holds === 'values' && this.#stored.includes(this.nameOf(key));
  }

  /** The form as it is now. */
  get #now(): Form {
    return { kind: this.kind, id: this.id.trim(), values: this.values, names: this.names };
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
    return this.#nameIn(this.#now, key);
  }

  #nameIn(form: Form, key: string): string {
    const typed = form.names[key];
    if (typed !== undefined) return typed.trim();
    const optional = fieldsOf(form.kind).some((f) => f.key === key && f.optional);
    return optional && this.holds === 'names' ? '' : suggestedName(form.id, key);
  }

  /** Why the form cannot be written yet, or undefined when it can. */
  get problem(): string | undefined {
    if (!this.loaded) return this.unsupported ?? 'Reading the config…';
    return this.#problemOf(this.#now, []);
  }

  /** Why `form` cannot be written, a value typed for a name in `taken` among the reasons. */
  #problemOf(form: Form, taken: readonly string[]): string | undefined {
    if (!AUTH_ID.test(form.id)) return 'Give the auth a camelCase ID, such as shopToken.';
    if (form.id === NO_AUTH) return '`none` means no auth where an auth is named; pick another ID.';
    const missing = fieldsOf(form.kind).find((f) => !f.optional && !this.#filled(form, f));
    if (missing) return `Fill in ${missing.label}.`;
    return (
      this.#idProblem(form, this.#ids) ??
      this.#patternProblem(form) ??
      this.#nameProblem(form, taken)
    );
  }

  /** Why an ID the auth adds is taken in the config: its own, or its client certificate's. */
  #idProblem(form: Form, ids: readonly string[]): string | undefined {
    const { auth, client } = AUTH_KINDS[form.kind].build(form.id, form.kind, {});
    const taken = [auth.id, client?.id].find((id) => typeof id === 'string' && ids.includes(id));
    return taken === undefined ? undefined : `The config has an ID ${String(taken)} already.`;
  }

  /** Why a field written as text does not fit its type (V2316); a `${…}` is checked when sent. */
  #patternProblem(form: Form): string | undefined {
    const bad = fieldsOf(form.kind).find(({ key, pattern }) => {
      const text = (form.values[key] ?? '').trim();
      return pattern && !text.includes('${') && !pattern.test.test(text);
    });
    return bad?.pattern ? `${bad.label} ${bad.pattern.says}.` : undefined;
  }

  #filled(form: Form, field: AuthField): boolean {
    if (field.choices) return true;
    const typed = (form.values[field.key] ?? '').trim() !== '';
    if (!field.secret) return typed;
    const name = this.#nameIn(form, field.key);
    return this.holds === 'names' ? name !== '' : typed || this.#stored.includes(name);
  }

  /** The secrets the form keeps: each secret field filled in, with its name. */
  #secretsOf(form: Form): Secret[] {
    return fieldsOf(form.kind)
      .filter((field) => field.secret && this.#filled(form, field))
      .map((field) => ({
        name: this.#nameIn(form, field.key),
        value: form.values[field.key] ?? '',
      }));
  }

  /** Why a secret's name is bad, a value typed for one in `taken` too; undefined when none is. */
  #nameProblem(form: Form, taken: readonly string[]): string | undefined {
    const secrets = this.#secretsOf(form);
    const names = secrets.map(({ name }) => name);
    const twice = names.find((name, at) => names.indexOf(name) !== at);
    if (twice) return `Two fields name the secret ${twice}.`;
    for (const { name, value } of secrets) {
      const problem = secretNameProblem(name, value ? taken : [], this.holds);
      if (problem) return problem;
    }
    return undefined;
  }

  /**
   * The secrets to keep: in the Scratch Pad each with a value typed, one left empty using the
   * one stored; in a project every name, the sink declaring those `.env.schema` lacks.
   */
  #fresh(form: Form): Secret[] {
    return this.#secretsOf(form).filter(({ value }) => this.holds === 'names' || value !== '');
  }

  /** Each field as the file writes it; a secret as its reference, never its value. */
  #written(form: Form): Record<string, string | string[]> {
    const written: Record<string, string | string[]> = {};
    for (const field of fieldsOf(form.kind)) {
      const text = (form.values[field.key] ?? field.choices?.[0] ?? '').trim();
      if (!this.#filled(form, field)) continue;
      if (field.secret) written[field.key] = secretRef(this.#nameIn(form, field.key));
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
    const { values, names } = this;
    const form: Form = { ...this.#now, values: { ...values }, names: { ...names } };
    const kept: string[] = [];
    try {
      return await this.#create(form, kept);
    } catch (error) {
      this.error = `${failure(error)}${await this.#left(form, kept)}`;
      return undefined;
    } finally {
      this.saving = false;
    }
  }

  /** `form` kept and written; each name kept is pushed onto `kept` as it is. */
  async #create(form: Form, kept: string[]): Promise<{ id: string; said: string } | undefined> {
    const { sink, config } = this.#secrets;
    this.#stored = await sink.names();
    this.error = this.#problemOf(form, this.#stored);
    if (this.error) return undefined;
    const planned = await this.#plan(form);
    if (!planned) return undefined;
    const fresh = this.#fresh(form);
    const said = fresh.length ? await sink.keep(fresh, (name) => kept.push(name)) : '';
    this.#forgetSecrets(form.kind);
    await config.write(planned.edits, planned.digest);
    return { id: form.id, said: `Added the auth ${form.id}. ${said}`.trim() };
  }

  /**
   * What a failed add leaves of what it kept (D1856, D1857): in the Scratch Pad the values stay
   * stored, for the next try to use; in a project the names it declared are taken back out.
   */
  async #left(form: Form, kept: readonly string[]): Promise<string> {
    if (kept.length === 0) return '';
    const [names, one] = [kept.join(', '), kept.length === 1];
    if (this.holds === 'values') {
      this.#nowStored(form, kept);
      return one
        ? ` ${names} is stored; leave its value empty to use it when you try again.`
        : ` ${names} are stored; leave their values empty to use them when you try again.`;
    }
    try {
      await this.#secrets.sink.release(kept);
      return '';
    } catch (error) {
      if (error instanceof StillDeclared) return ` ${error.message}`;
      return ` ${names} ${one ? 'stays' : 'stay'} declared in .env.schema with no value, which stops every run (V5114): remove ${one ? 'it' : 'them'} in Settings › Secrets.`;
    }
  }

  /** Notes `kept` as stored and forgets the values typed for them, so the next try uses them. */
  #nowStored(form: Form, kept: readonly string[]): void {
    this.#stored = [...this.#stored.filter((name) => !kept.includes(name)), ...kept];
    const keys = fieldsOf(form.kind)
      .filter((f) => kept.includes(this.#nameIn(form, f.key)))
      .map((f) => f.key);
    this.values = Object.fromEntries(
      Object.entries(this.values).filter(([key]) => !keys.includes(key)),
    );
  }

  /**
   * The edits over the config as it is now, previewed by the engine: every way they could not
   * fit is found before a secret is kept. Nothing when they cannot be made (`error` says why).
   */
  async #plan(form: Form): Promise<{ edits: PointerEdit[]; digest: string } | undefined> {
    const { path, text, digest } = await this.#secrets.config.read();
    if (path !== CONFIG_PATH) {
      this.error = JSON_NOTE;
      return undefined;
    }
    const shape = parseShape(text);
    if (shape === undefined) {
      this.error = `${CONFIG_PATH} does not parse; fix it in the editor first.`;
      return undefined;
    }
    this.#ids = [...idsOf(shape)];
    this.error = this.#idProblem(form, this.#ids);
    const built = AUTH_KINDS[form.kind].build(form.id, form.kind, this.#written(form));
    const planned = this.error === undefined ? authEdits(built, shape) : undefined;
    if (planned && 'problem' in planned) this.error = planned.problem;
    if (!planned || 'problem' in planned) return undefined;
    const declaring = this.#fresh(form).map(({ name }) => name);
    await this.#secrets.config.preview(planned.edits, digest, declaring);
    return { edits: planned.edits, digest };
  }

  /** Switches to the type `kind`, forgetting the fields of the one before. */
  choose(kind: AuthKindId): void {
    this.kind = kind;
    this.names = {};
    this.clear();
  }

  /** Forgets the values of the secret fields of `kind`, keeping the rest for another try. */
  #forgetSecrets(kind: AuthKindId): void {
    const secret = fieldsOf(kind)
      .filter((f) => f.secret)
      .map((f) => f.key);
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
