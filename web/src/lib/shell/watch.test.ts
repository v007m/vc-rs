import { describe, expect, it } from 'vitest';
import { Code, ConnectError } from '@connectrpc/connect';
import { fakeEngine } from '#lib/testing/engine.ts';
import { FileWatch, type Visibility } from './watch.svelte.ts';

/** Resolves once `ready` holds, checking every few milliseconds. */
async function until(ready: () => boolean): Promise<void> {
  for (let i = 0; i < 200 && !ready(); i += 1) await new Promise((r) => setTimeout(r, 5));
  expect(ready()).toBe(true);
}

/** A page whose visibility the test sets, telling the watch of each change. */
function fakePage(
  visible: boolean,
): Visibility & { show(shown: boolean): void; listeners: number } {
  const listeners = new Set<() => void>();
  return {
    visible: () => visible,
    onChange(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    show(shown) {
      visible = shown;
      for (const listener of listeners) listener();
    },
    get listeners() {
      return listeners.size;
    },
  };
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

  it('closes the stream while the page is hidden and on its return opens it and bumps', async () => {
    let opened = 0;
    let open = 0;
    const page = fakePage(true);
    const watch = new FileWatch(
      fakeEngine({
        async *watchFiles(_request, context) {
          opened += 1;
          open += 1;
          try {
            yield { paths: ['services/users/crud.test.yaml'] };
            await new Promise((done) => context.signal.addEventListener('abort', done));
          } finally {
            open -= 1;
          }
        },
      }),
      1,
      page,
    );
    const stop = watch.start();
    await until(() => watch.revision === 1);
    expect([watch.status, watch.missed]).toEqual(['watching', false]);
    page.show(false);
    await until(() => open === 0);
    expect([watch.status, watch.revision]).toEqual(['hidden', 1]);
    page.show(true);
    expect([watch.revision, watch.missed, watch.changed]).toEqual([2, true, []]);
    await until(() => watch.revision === 3);
    expect([opened, watch.missed, watch.changed]).toEqual([
      2,
      false,
      ['services/users/crud.test.yaml'],
    ]);
    stop();
    await until(() => open === 0);
    expect(page.listeners).toBe(0);
  });

  it('opens nothing while hidden, and does not bump on the first showing', async () => {
    let opened = 0;
    const page = fakePage(false);
    const watch = new FileWatch(
      fakeEngine({
        // eslint-disable-next-line require-yield -- it stays open and sends nothing
        async *watchFiles() {
          opened += 1;
          await new Promise(() => {});
        },
      }),
      1,
      page,
    );
    const stop = watch.start();
    await new Promise((r) => setTimeout(r, 20));
    expect([opened, watch.status]).toEqual([0, 'hidden']);
    page.show(true);
    await until(() => opened === 1);
    expect(watch.revision).toBe(0);
    stop();
  });

  it('stops asking a server with no room for one more watcher until the page is shown again', async () => {
    let opened = 0;
    const page = fakePage(true);
    const watch = new FileWatch(
      fakeEngine({
        // eslint-disable-next-line require-yield -- it refuses before it sends
        async *watchFiles() {
          opened += 1;
          throw new ConnectError('too many file watches are open', Code.ResourceExhausted);
        },
      }),
      1,
      page,
    );
    const stop = watch.start();
    await until(() => watch.status === 'full');
    await new Promise((r) => setTimeout(r, 20));
    expect(opened).toBe(1);
    page.show(false);
    page.show(true);
    await until(() => opened === 2);
    stop();
  });
});
