import { type RunnerOptions } from '@v007m/vibranium-sdk/runner';

/** The preset's options; `profile`, `sets` and `timeout` apply to every vc run it starts. */
export interface VibraniumOptions extends RunnerOptions {
  /** The vc project root; Jest's `rootDir` when not given. */
  readonly root?: string;
}

/** The options of the runs alone, as the stub embeds them. */
export function runnerOptions(options: VibraniumOptions): RunnerOptions {
  return {
    ...(options.profile === undefined ? {} : { profile: options.profile }),
    ...(options.sets === undefined ? {} : { sets: options.sets }),
    ...(options.timeout === undefined ? {} : { timeout: options.timeout }),
  };
}
