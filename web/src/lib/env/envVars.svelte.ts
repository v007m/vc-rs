import { ConnectError } from '@connectrpc/connect';
import type { ConfigValue, SettingsPort } from '#lib/settings/port.ts';
import { activeVars, globalsCount } from './env.ts';

/**
 * What the environment picker shows under the active profiles: every value `ExplainConfig`
 * gives for them (masked by the engine), read again whenever the profiles change. A slower
 * answer for profiles no longer active is dropped.
 */
export class EnvVars {
  values: readonly ConfigValue[] = $state.raw([]);
  loading = $state(false);
  error: string | undefined = $state();
  readonly vars = $derived(activeVars(this.values));
  readonly globals = $derived(globalsCount(this.values));
  readonly #port: Pick<SettingsPort, 'explain'>;
  #asked = 0;

  constructor(port: Pick<SettingsPort, 'explain'>) {
    this.#port = port;
  }

  /** Explains the settings under `active`, the main profile first. */
  async load(active: readonly string[]): Promise<void> {
    const asked = ++this.#asked;
    this.loading = true;
    try {
      const { values } = await this.#port.explain(active);
      if (asked !== this.#asked) return;
      this.values = values;
      this.error = undefined;
    } catch (error) {
      if (asked === this.#asked) this.error = ConnectError.from(error).rawMessage;
    } finally {
      if (asked === this.#asked) this.loading = false;
    }
  }
}
