import { ConnectError, type Client } from '@connectrpc/connect';
import type { EngineService } from '#lib/gen/vibranium/engine/v1/engine_pb.ts';

/** A Scratch Pad secret by name, and whether the OS keychain holds a value for it. */
export type ScratchSecret = Readonly<{ name: string; stored: boolean }>;

/**
 * The secrets, and how long a stored value lasts when the OS keychain forgets values on its own
 * (on Linux, the login session; D1755); empty where a value stays until it is deleted.
 */
export type Listed = Readonly<{ entries: ScratchSecret[]; lifetime: string }>;

/** What a delete did: the names gone, and those kept because a saved request uses them. */
export type Removed = Readonly<{ removed: readonly string[]; kept: readonly string[] }>;

/**
 * The Scratch Pad's secrets as the engine serves them (D1704): by name only. A value goes one
 * way, into the keychain, and no call gives one back.
 */
export interface ScratchSecretsPort {
  list(): Promise<Listed>;
  set(name: string, value: string): Promise<void>;
  remove(names: readonly string[] | 'all'): Promise<Removed>;
}

type SecretsClient = Pick<
  Client<typeof EngineService>,
  'listScratchpadSecrets' | 'setSecret' | 'removeSecrets'
>;

/** The port over ListScratchpadSecrets, SetSecret and RemoveSecrets. */
export function scratchSecretsPort(client: SecretsClient): ScratchSecretsPort {
  return {
    async list() {
      const { secrets, lifetime } = await client.listScratchpadSecrets({});
      return { entries: secrets.map(({ name, stored }) => ({ name, stored })), lifetime };
    },
    async set(name, value) {
      await client.setSecret({ name, value });
    },
    async remove(names) {
      const all = names === 'all';
      const { removed, kept } = await client.removeSecrets({ names: all ? [] : [...names], all });
      return { removed, kept };
    },
  };
}

/** The words for what a delete did. */
export function removedLine({ removed, kept }: Removed): string {
  const gone = removed.length > 0 ? [`Deleted ${removed.join(', ')}.`] : [];
  const stay = kept.map(
    (name) => `The value of ${name} is deleted; its name stays, since a saved request uses it.`,
  );
  return [...gone, ...stay].join(' ') || 'Nothing to delete.';
}

/** `lifetime` as a sentence for the screen: `On Linux … again.`; empty when it is. */
export function lifetimeLine(lifetime: string): string {
  return lifetime ? `${lifetime.charAt(0).toUpperCase()}${lifetime.slice(1)}.` : '';
}

/** The secrets list on Your settings in the Scratch Pad; it holds names, never a value. */
export class ScratchSecrets {
  entries: readonly ScratchSecret[] = $state.raw([]);
  /** How long a stored value lasts, as [`Listed`] says; empty when until deleted. */
  lifetime = $state('');
  state: 'loading' | 'idle' | 'busy' = $state('loading');
  error: string | undefined = $state();
  notice: string | undefined = $state();
  readonly #port: ScratchSecretsPort;

  constructor(port: ScratchSecretsPort) {
    this.#port = port;
  }

  async load(): Promise<void> {
    await this.#act(async () => {
      this.#show(await this.#port.list());
    });
  }

  /** Stores `value` as `name`, new or replaced; true once stored. */
  async store(name: string, value: string): Promise<boolean> {
    return this.#act(async () => {
      await this.#port.set(name, value);
      this.#show(await this.#port.list());
      this.notice = `Stored ${name}.`;
    });
  }

  async remove(names: readonly string[]): Promise<void> {
    await this.#removing(names);
  }

  async removeAll(): Promise<void> {
    await this.#removing('all');
  }

  async #removing(names: readonly string[] | 'all'): Promise<void> {
    await this.#act(async () => {
      const done = await this.#port.remove(names);
      this.#show(await this.#port.list());
      this.notice = removedLine(done);
    });
  }

  #show({ entries, lifetime }: Listed): void {
    this.entries = entries;
    this.lifetime = lifetime;
  }

  /** Runs `work`, keeping the engine's reason when it fails; true when it did not. */
  async #act(work: () => Promise<void>): Promise<boolean> {
    this.state = this.state === 'loading' ? 'loading' : 'busy';
    this.notice = undefined;
    try {
      await work();
      this.error = undefined;
      return true;
    } catch (error) {
      this.error = ConnectError.from(error).rawMessage;
      return false;
    } finally {
      this.state = 'idle';
    }
  }
}
