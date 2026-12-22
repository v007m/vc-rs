import { describe, expect, it } from 'vitest';
import { Code, ConnectError } from '@connectrpc/connect';
import { fakeEngine } from '#lib/testing/engine.ts';
import { FileWatch } from './watch.svelte.ts';

/** Resolves once `ready` holds, checking every few milliseconds. */
async function until(ready: () => boolean): Promise<void> {
  for (let i = 0; i < 200 && !ready(); i += 1) await new Promise((r) => setTimeout(r, 5));
  expect(ready()).toBe(true);
}

describe('FileWatch', () => {
  it('bumps its revision with each batch and keeps the last one', async () => {
    const watch = new FileWatch(
      fakeEngine({
        async *watchFiles() {
          yield { paths: ['services/users/crud.test.yaml'] };
          yield { paths: ['vibranium.config.yaml', 'services/users/users.api.yaml'] };
          await new Promise(() => {});
        },
      }),
    );
    const stop = watch.start();
    await until(() => watch.revision === 2);
    expect(watch.changed).toEqual(['vibranium.config.yaml', 'services/users/users.api.yaml']);
    stop();
  });

  it('opens the stream again after it fails, until stopped', async () => {
    let opened = 0;
    const watch = new FileWatch(
      fakeEngine({
        // eslint-disable-next-line require-yield -- it fails before it sends
        async *watchFiles() {
          opened += 1;
          throw new ConnectError('no project yet', Code.FailedPrecondition);
        },
      }),
      1,
    );
    const stop = watch.start();
    await until(() => opened >= 3);
    stop();
    const stopped = opened;
    await new Promise((r) => setTimeout(r, 20));
    expect(opened).toBeLessThanOrEqual(stopped + 1);
    expect(watch.revision).toBe(0);
  });
});
