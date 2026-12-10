import { resolve } from 'node:path';
import { type CallbackEntry } from '../builders/callback.js';
import { formatSite } from '../builders/site.js';
import { type TestJson } from '../gen/vibranium/results/v1/results_pb.js';
import { Project, type SetValue } from '../engine/project.js';
import {
  type Collected,
  type CollectedFile,
  type CollectedInstance,
  addModules,
} from './collect.js';
import { TestFailure, failureText } from './failure.js';

/** What the runtime needs of a test framework: Vitest and Jest each adapt theirs to it. */
export interface Framework {
  describe(name: string, body: () => void): void;
  /** A test; `skip` marks it skipped where the framework can, else it passes. */
  test(
    name: string,
    body: (skip: (reason: string) => void) => Promise<void>,
    timeout: number,
  ): void;
  /** Runs `start` before a describe block's tests, with which of its tests will run. */
  beforeAll(start: (willRun: (name: string) => boolean) => Promise<void>, timeout: number): void;
  afterAll(end: () => Promise<void>, timeout: number): void;
  /** The absolute path of the test file the framework is collecting. */
  currentFile(): string | undefined;
}

/** The options a plugin takes for the runs it starts. */
export interface RunnerOptions {
  readonly profile?: string | readonly string[];
  readonly sets?: Readonly<Record<string, SetValue>>;
  /** How long one test instance may take, in ms; 300 000 when not given. */
  readonly timeout?: number;
}

export interface SuiteOptions {
  /** The absolute path of the runner test file: a `*.vc.ts` module or a `*.test.yaml` file. */
  readonly file: string;
  readonly collected: Collected;
  /** Imports a module through the framework, so its inline functions run in this process. */
  readonly load: (path: string) => Promise<unknown>;
  readonly options?: RunnerOptions;
}

const START_TIMEOUT = 120_000;
const TEST_TIMEOUT = 300_000;

type Outcome = { readonly test: TestJson } | { readonly error: string };

const keyOf = (test: string, row: number | undefined, repeat: number): string =>
  `${test}\0${row ?? ''}\0${repeat}`;
const instanceKey = (item: CollectedInstance): string =>
  keyOf(item.test, item.exampleRow, item.repeatIndex);

/** The project a runner test file runs with, built on first use from every code module. */
class Session {
  readonly #options: SuiteOptions;
  readonly #root: string;
  readonly #thrown: { error: unknown; entry: CallbackEntry }[] = [];
  #project: Promise<Project> | undefined;

  constructor(options: SuiteOptions, root: string) {
    this.#options = options;
    this.#root = root;
  }

  project(): Promise<Project> {
    this.#project ??= this.#open();
    return this.#project;
  }

  async #open(): Promise<Project> {
    const { profile, sets } = this.#options.options ?? {};
    const p = new Project({
      root: this.#root,
      ...(profile === undefined ? {} : { profile }),
      ...(sets === undefined ? {} : { sets }),
      onCallbackError: (error, entry) => this.#thrown.push({ error, entry }),
    });
    try {
      await addModules(p, this.#options.load);
      return p;
    } catch (error) {
      await p.close();
      throw error;
    }
  }

  /** The failure text, with the stack of each inline function whose error it reports. */
  async failure(test: TestJson): Promise<TestFailure> {
    const p = await this.project();
    let text = failureText(test, this.#root, (file, line, column) => p.siteOf(file, line, column));
    for (const { error, entry } of this.#thrown) {
      const message = error instanceof Error ? error.message : String(error);
      if (!message || !text.includes(message)) continue;
      const stack = error instanceof Error ? (error.stack ?? message) : message;
      text += `\n\nthe inline function at ${formatSite(entry.site, this.#root)} threw:\n${stack}`;
    }
    return new TestFailure(test, text);
  }

  async close(): Promise<void> {
    const p = await this.#project?.catch(() => undefined);
    await p?.close();
  }
}

/** The selectors for `chosen`: the whole file, whole tests, or single instances (`test:n`). */
export function selectors(file: CollectedFile, chosen: readonly CollectedInstance[]): string[] {
  if (chosen.length === file.instances.length) return [file.id];
  const picked = new Set(chosen.map((item) => `${item.test}:${item.ordinal}`));
  const tests = [...new Set(file.instances.map((item) => item.test))];
  return tests.flatMap((test) => {
    const all = file.instances.filter((item) => item.test === test);
    const some = all.filter((item) => picked.has(`${item.test}:${item.ordinal}`));
    if (some.length === all.length) return [test];
    return some.map((item) => `${test}:${item.ordinal}`);
  });
}

/** One vc test file's run: it starts before the file's tests, and each test awaits its instance. */
class FileRun {
  readonly #session: Session;
  readonly #file: CollectedFile;
  readonly #slots = new Map<string, Promise<Outcome>>();

  constructor(session: Session, file: CollectedFile) {
    this.#session = session;
    this.#file = file;
  }

  start(willRun: (name: string) => boolean): void {
    const chosen = this.#file.instances.filter((item) => willRun(item.name));
    if (chosen.length > 0) this.#run(selectors(this.#file, chosen), chosen);
  }

  /** Starts a run of `select`; a slot per instance settles as its test finishes, never rejecting. */
  #run(select: readonly string[], instances: readonly CollectedInstance[]): void {
    const waiting = new Map<string, (outcome: Outcome) => void>();
    for (const item of instances) {
      this.#slots.set(
        instanceKey(item),
        new Promise((settle) => waiting.set(instanceKey(item), settle)),
      );
    }
    const finish = (error: string) => {
      for (const settle of waiting.values()) settle({ error });
    };
    void this.#stream(select, waiting).then(finish, (error: unknown) =>
      finish(error instanceof Error ? error.message : String(error)),
    );
  }

  async #stream(
    select: readonly string[],
    waiting: Map<string, (outcome: Outcome) => void>,
  ): Promise<string> {
    const p = await this.#session.project();
    const run = p.run({ select, record: false });
    for await (const event of run.events()) {
      if (event.type !== 'testFinished' || !event.data.test) continue;
      const test = event.data.test;
      const key = keyOf(test.id ?? '', test.exampleRow, test.repeatIndex ?? 0);
      waiting.get(key)?.({ test });
      waiting.delete(key);
    }
    const result = await run;
    return `vc ended the run (${result.status}) before this test finished`;
  }

  /**
   * Runs the test of `item`: passes, skips, or throws its failure. A slot is used once, so a
   * framework retry runs the instance again on its own.
   */
  async settle(item: CollectedInstance, skip: (reason: string) => void): Promise<void> {
    const key = instanceKey(item);
    if (!this.#slots.has(key)) this.#run([`${item.test}:${item.ordinal}`], [item]);
    const outcome = await (this.#slots.get(key) as Promise<Outcome>);
    this.#slots.delete(key);
    if ('error' in outcome) throw new Error(outcome.error);
    switch (outcome.test.status) {
      case 'TEST_STATUS_PASSED':
      case 'TEST_STATUS_FLAKY':
      case 'TEST_STATUS_ALLOWED_FAILURE':
        return;
      case 'TEST_STATUS_SKIPPED':
        skip(outcome.test.reason ?? 'skipped');
        return;
      default:
        throw await this.#session.failure(outcome.test);
    }
  }
}

/** An error whose stack is its message: the text says where, and no runtime frame is noise. */
function bare(message: string): Error {
  const error = new Error(message);
  error.stack = message;
  return error;
}

/**
 * Defines the runner tests of one runner test file (D1094): a describe block per vc test file,
 * a test per instance. Only the file the framework is collecting defines tests, so importing
 * another code module for its builders adds none.
 */
export function defineSuite(framework: Framework, options: SuiteOptions): void {
  const current = framework.currentFile();
  if (current === undefined || resolve(current) !== resolve(options.file)) return;
  const { collected } = options;
  if ('error' in collected) throw bare(collected.error);
  const timeout = options.options?.timeout ?? TEST_TIMEOUT;
  if (collected.files.every((file) => file.instances.length === 0)) {
    framework.test('has no vc tests', async (skip) => skip('the file has no vc tests'), timeout);
    return;
  }
  const session = new Session(options, collected.root);
  for (const file of collected.files) {
    framework.describe(file.id, () => {
      const run = new FileRun(session, file);
      framework.beforeAll(async (willRun) => run.start(willRun), START_TIMEOUT);
      for (const item of file.instances) {
        framework.test(item.name, (skip) => run.settle(item, skip), timeout);
      }
    });
  }
  framework.afterAll(() => session.close(), START_TIMEOUT);
}
