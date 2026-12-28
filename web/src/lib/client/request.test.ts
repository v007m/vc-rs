import { ConnectError, Code } from '@connectrpc/connect';
import { describe, expect, it, vi } from 'vitest';
import type { ApiDraft } from './port.ts';
import { ApiRequest } from './request.svelte.ts';
import type { Secret, SecretSink } from './secretSink.ts';

const REF = '${secret.X_API_KEY}';

async function opened() {
  const port = {
    readDefinition: vi.fn(async () => ({
      path: 'services/shop/shop.api.yaml',
      pointer: '/apis/0',
      digest: 'd1',
      node: { id: 'list', method: 'GET', path: '/items', headers: { 'x-api-key': 'typed' } },
    })),
    explainApi: vi.fn(async () => ({ vars: [], headers: [], curl: '', notices: [] })),
    editFile: vi.fn<(draft: ApiDraft, write: boolean) => Promise<{ diff: string; digest: string }>>(
      async () => ({ diff: '', digest: 'd2' }),
    ),
  };
  const sink: SecretSink = {
    holds: 'names',
    names: vi.fn(async () => []),
    keep: vi.fn(async (secrets: readonly Secret[], kept?: (name: string) => void) => {
      secrets.forEach(({ name }) => kept?.(name));
      return 'Declared.';
    }),
    release: vi.fn(async () => {}),
  };
  const request = new ApiRequest(port as never, 'shop#list');
  await request.load();
  const lock = request.deferred(sink);
  return { request, port, sink, lock };
}

/** Locks the header as LockDialog does: the sink keeps the name, the row reads the reference. */
async function locked(request: ApiRequest, lock: SecretSink): Promise<string> {
  const said = await lock.keep([{ name: 'X_API_KEY', value: '' }]);
  const row = request.form.headers[0];
  if (row) row.value = REF;
  return said;
}

describe('ApiRequest lock in a project (D1861)', () => {
  it('declares nothing when the header is locked, nor once the tab is reverted', async () => {
    const { request, sink, lock } = await opened();
    expect(await locked(request, lock)).toBe('X_API_KEY goes into .env.schema when you save.');
    request.discard();
    await locked(request, lock);
    await request.load();
    expect(sink.keep).not.toHaveBeenCalled();
  });

  it('declares the name the saved header reads, then saves', async () => {
    const { request, port, sink, lock } = await opened();
    await locked(request, lock);
    await request.save();
    expect(sink.keep).toHaveBeenCalledWith(
      [{ name: 'X_API_KEY', value: '' }],
      expect.any(Function),
    );
    expect(vi.mocked(sink.keep).mock.invocationCallOrder[0]).toBeLessThan(
      port.editFile.mock.invocationCallOrder[0] ?? 0,
    );
    expect(request.saved).toBeDefined();
    expect(sink.release).not.toHaveBeenCalled();
  });

  it('declares nothing when a later save cannot be sent, after one that was', async () => {
    const { request, sink, lock } = await opened();
    request.form.method = 'POST';
    await request.save();
    expect(request.saved).toBeDefined();
    await locked(request, lock);
    request.form.bodyMode = 'json';
    request.form.body = '{';
    await request.save();
    expect([sink.keep, sink.release].map((f) => vi.mocked(f).mock.calls.length)).toEqual([0, 0]);
  });

  it('takes the declaration back out when the save fails, and declares none the edits dropped', async () => {
    const { request, port, sink, lock } = await opened();
    await locked(request, lock);
    port.editFile.mockRejectedValueOnce(new ConnectError('moved', Code.Aborted));
    await request.save();
    expect(sink.release).toHaveBeenCalledWith(['X_API_KEY']);
    const row = request.form.headers[0];
    if (row) row.value = 'typed again';
    vi.mocked(sink.keep).mockClear();
    request.form.method = 'POST';
    await request.save();
    expect(sink.keep).not.toHaveBeenCalled();
  });
});
