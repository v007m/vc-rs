import { PassThrough } from 'node:stream';
import { describe, expect, it, vi } from 'vitest';
import {
  ConnectionError,
  EngineError,
  JsonRpcClient,
  MOST_CALLS,
  RpcError,
} from '../src/rpc/client.js';
import { FrameDecoder, FramingError, MAX_MESSAGE, encodeFrame } from '../src/rpc/framing.js';

const frame = (text: string): Buffer =>
  Buffer.from(`Content-Length: ${Buffer.byteLength(text)}\r\n\r\n${text}`);

describe('framing', () => {
  it('encodes a message with its byte length', () => {
    expect(encodeFrame({ a: 'é' }).toString()).toBe('Content-Length: 10\r\n\r\n{"a":"é"}');
  });

  it('waits for the rest of a partial frame, split anywhere', () => {
    const bytes = frame('{"id":1,"text":"héllo"}');
    for (let cut = 1; cut < bytes.length; cut += 1) {
      const decoder = new FrameDecoder();
      expect(decoder.push(bytes.subarray(0, cut))).toEqual([]);
      expect(decoder.push(bytes.subarray(cut))).toEqual(['{"id":1,"text":"héllo"}']);
      expect(decoder.pending).toBe(0);
    }
  });

  it('gives two frames in one chunk, and keeps the start of a third', () => {
    const decoder = new FrameDecoder();
    const third = frame('{"c":3}');
    const chunk = Buffer.concat([frame('{"a":1}'), frame('{"b":2}'), third.subarray(0, 5)]);
    expect(decoder.push(chunk)).toEqual(['{"a":1}', '{"b":2}']);
    expect(decoder.pending).toBe(5);
    expect(decoder.push(third.subarray(5))).toEqual(['{"c":3}']);
  });

  it('ignores other headers and reads the length case-insensitively', () => {
    const decoder = new FrameDecoder();
    const chunk = Buffer.from(
      'content-type: application/vscode-jsonrpc\r\ncontent-length: 2\r\n\r\n{}',
    );
    expect(decoder.push(chunk)).toEqual(['{}']);
  });

  it('skips a header line with no colon, as vc does, and reads lines up to 1 KiB', () => {
    const decoder = new FrameDecoder();
    const long = `X-Pad: ${'a'.repeat(1000)}`;
    const chunk = Buffer.from(`garbage\r\n${long}\r\nContent-Length: 2\r\n\r\n{}`);
    expect(decoder.push(chunk)).toEqual(['{}']);
  });

  it('ends the header block at the first empty line, each line ending in CRLF or LF, as vc does', () => {
    const lf = Buffer.from('Content-Length: 2\n\n{}Content-Length: 7\r\n\n{"a":1}');
    for (let cut = 0; cut <= lf.length; cut += 1) {
      const decoder = new FrameDecoder();
      const bodies = [...decoder.push(lf.subarray(0, cut)), ...decoder.push(lf.subarray(cut))];
      expect(bodies).toEqual(['{}', '{"a":1}']);
      expect(decoder.pending).toBe(0);
    }
    const mixed = Buffer.from('X-One: 1\nContent-Length: 2\r\nX-Two: 2\n\r\n{}');
    expect(new FrameDecoder().push(mixed)).toEqual(['{}']);
    const blank = Buffer.from('Content-Length: 9\r\nContent-Length: 2\r\n  \t\r\n{}');
    expect(new FrameDecoder().push(blank)).toEqual(['{}']);
  });

  it('copies a 16 MiB frame in 64 KiB chunks once, not once a chunk', () => {
    const text = JSON.stringify('x'.repeat(MAX_MESSAGE - 2));
    const whole = frame(text);
    const concat = vi.spyOn(Buffer, 'concat');
    const decoder = new FrameDecoder();
    const bodies: string[] = [];
    let copied: number;
    try {
      for (let at = 0; at < whole.length; at += 64 * 1024) {
        bodies.push(...decoder.push(whole.subarray(at, at + 64 * 1024)));
      }
      copied = concat.mock.results.reduce((n, r) => n + (r.value as Buffer).length, 0);
    } finally {
      concat.mockRestore();
    }
    expect(bodies).toHaveLength(1);
    expect(bodies[0] === text).toBe(true);
    expect(decoder.pending).toBe(0);
    expect(copied).toBeLessThanOrEqual(2 * whole.length);
  });

  it('reads header lines as UTF-8, as vc does', () => {
    const nbsp = Buffer.from('X-Name: é\r\nContent-Length: 2\r\n\u00a0\r\n{}', 'utf8');
    expect(new FrameDecoder().push(nbsp)).toEqual(['{}']);
    const invalid = Buffer.concat([Buffer.from('X: '), Buffer.from([0xff]), Buffer.from('\r\n')]);
    expect(() => new FrameDecoder().push(invalid)).toThrow('a header line is not UTF-8');
  });

  it('counts the 1 KiB line limit with the line ending, LF or CRLF', () => {
    const pad = (bytes: number): string => `X-Pad: ${'a'.repeat(bytes - 'X-Pad: '.length)}`;
    const lf = Buffer.from(`${pad(1023)}\nContent-Length: 2\n\n{}`);
    expect(new FrameDecoder().push(lf)).toEqual(['{}']);
    const crlf = Buffer.from(`${pad(1022)}\r\nContent-Length: 2\r\n\r\n{}`);
    expect(new FrameDecoder().push(crlf)).toEqual(['{}']);
    expect(() => new FrameDecoder().push(Buffer.from(pad(1024)))).toThrow(
      'a header line is over 1024 bytes',
    );
    expect(new FrameDecoder().push(Buffer.from(pad(1023)))).toEqual([]);
    const over = Buffer.from(`${pad(1024)}\nContent-Length: 2\n\n{}`);
    expect(() => new FrameDecoder().push(over)).toThrow('a header line is over 1024 bytes');
  });

  it('refuses a header line over 1 KiB, before it ends', () => {
    const decoder = new FrameDecoder();
    expect(() => decoder.push(Buffer.from(`X-Pad: ${'a'.repeat(2000)}`))).toThrow(
      'a header line is over 1024 bytes',
    );
    const ended = new FrameDecoder();
    const line = `X-Pad: ${'a'.repeat(1100)}\r\nContent-Length: 2\r\n\r\n{}`;
    expect(() => ended.push(Buffer.from(line))).toThrow('a header line is over 1024 bytes');
  });

  it('refuses a frame over the limit, before reading its body', () => {
    const decoder = new FrameDecoder();
    expect(() => decoder.push(Buffer.from(`Content-Length: ${MAX_MESSAGE + 1}\r\n\r\n`))).toThrow(
      /over the 16777216-byte limit/,
    );
    expect(() => encodeFrame({ text: 'x'.repeat(MAX_MESSAGE) })).toThrow(FramingError);
  });

  it('refuses bad headers, and stays failed after', () => {
    const bad =
      (text: string): (() => string[]) =>
      () =>
        new FrameDecoder().push(Buffer.from(text));
    expect(bad('Content-Length: ten\r\n\r\n')).toThrow(/not a number: ten/);
    expect(bad('Content-Length: -1\r\n\r\n')).toThrow(/not a number/);
    expect(bad('Content-Type: x\r\n\r\n')).toThrow(/no Content-Length/);
    expect(bad('garbage\r\n\r\n')).toThrow(/no Content-Length/);
    expect(bad('\n{}')).toThrow(/no Content-Length/);
    expect(bad('X: 1\n'.repeat(2000))).toThrow(/never ends/);
    expect(bad('X: 1\r\n'.repeat(2000))).toThrow(/never ends/);
    const decoder = new FrameDecoder();
    expect(() => decoder.push(Buffer.from('nope\r\n\r\n'))).toThrow(FramingError);
    expect(() => decoder.push(frame('{}'))).toThrow(FramingError);
  });
});

/** A client wired to a scripted server: `reply` gets each request and may answer. */
function wired(
  reply: (
    message: { id: number; method: string; params: unknown },
    send: (m: object) => void,
  ) => void,
) {
  const toServer = new PassThrough();
  const toClient = new PassThrough();
  const send = (message: object): void => {
    toClient.write(encodeFrame({ jsonrpc: '2.0', ...message }));
  };
  const decoder = new FrameDecoder();
  const seen: unknown[] = [];
  toServer.on('data', (chunk: Buffer) => {
    for (const body of decoder.push(chunk)) {
      const message = JSON.parse(body) as { id: number; method: string; params: unknown };
      seen.push(message);
      reply(message, send);
    }
  });
  return { client: new JsonRpcClient(toClient, toServer), toClient, seen, send };
}

describe('JSON-RPC client', () => {
  it('matches responses to requests by id, in any order', async () => {
    const held: { id: number; params: unknown }[] = [];
    const { client } = wired((message, send) => {
      held.push(message);
      if (held.length === 2) for (const m of held.reverse()) send({ id: m.id, result: m.params });
    });
    const [a, b] = await Promise.all([
      client.request('x', { n: 1 }),
      client.request('x', { n: 2 }),
    ]);
    expect(a).toEqual({ n: 1 });
    expect(b).toEqual({ n: 2 });
  });

  it('sends JSON-RPC 2.0 requests', async () => {
    const { client, seen } = wired((m, send) => send({ id: m.id, result: null }));
    await client.request('engine/compile', { overlay: {} });
    expect(seen).toEqual([
      { jsonrpc: '2.0', id: 1, method: 'engine/compile', params: { overlay: {} } },
    ]);
  });

  it('routes run events to their request by id, before its result', async () => {
    const { client } = wired((m, send) => {
      send({ method: 'engine/runEvent', params: { id: m.id, event: { seq: '1' } } });
      send({ method: 'engine/runEvent', params: { id: 99, event: { seq: 'other' } } });
      send({ method: 'engine/runEvent', params: { id: m.id, event: { seq: '2' } } });
      send({ id: m.id, result: null });
    });
    const events: unknown[] = [];
    await client.request('engine/run', {}, (params) => events.push(params));
    expect(events).toEqual([
      { id: 1, event: { seq: '1' } },
      { id: 1, event: { seq: '2' } },
    ]);
  });

  it('fails only the request whose event handler throws, and keeps the connection', async () => {
    const { client, send } = wired(() => undefined);
    const bad = client.request('engine/run', {}, () => {
      throw new Error('bad event');
    });
    const events: unknown[] = [];
    const good = client.request('engine/run', {}, (params) => events.push(params));
    send({ method: 'engine/runEvent', params: { id: 1, event: { seq: '1' } } });
    send({ method: 'engine/runEvent', params: { id: 2, event: { seq: '1' } } });
    send({ method: 'engine/runEvent', params: { id: 1, event: { seq: '2' } } });
    send({ id: 1, result: null });
    send({ id: 2, result: null });
    await expect(bad).rejects.toThrow('bad event');
    await expect(good).resolves.toBeNull();
    expect(events).toEqual([{ id: 2, event: { seq: '1' } }]);
    expect(client.closed).toBe(false);
  });

  it('holds the slot of a request whose event handler threw until its answer, and skips its later events', async () => {
    const { client, seen, send } = wired(() => undefined);
    let handled = 0;
    const failing = Array.from({ length: MOST_CALLS }, () =>
      client.request('engine/run', {}, () => {
        handled += 1;
        throw new Error('bad event');
      }),
    );
    let settled = 0;
    for (const request of failing)
      request.then(
        () => (settled += 1),
        () => (settled += 1),
      );
    await vi.waitFor(() => expect(seen).toHaveLength(MOST_CALLS));
    for (let id = 1; id <= MOST_CALLS; id += 1) {
      send({ method: 'engine/runEvent', params: { id, event: { seq: '1' } } });
      send({ method: 'engine/runEvent', params: { id, event: { seq: '2' } } });
    }
    const next = client.request('x', {});
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(handled).toBe(MOST_CALLS);
    expect(settled).toBe(0);
    expect(seen).toHaveLength(MOST_CALLS);
    send({ id: 1, result: null });
    await expect(failing[0]).rejects.toThrow('bad event');
    await vi.waitFor(() => expect(seen).toHaveLength(MOST_CALLS + 1));
    send({ id: MOST_CALLS + 1, result: 'ok' });
    await expect(next).resolves.toBe('ok');
    client.fail(new ConnectionError('closed'));
    await expect(failing[1]).rejects.toThrow('bad event');
  });

  it('maps errors, with the Connect code for engine errors', async () => {
    const { client } = wired((m, send) => {
      if (m.method === 'engine')
        send({
          id: m.id,
          error: { code: -32000, message: 'no run 9', data: { code: 'not_found' } },
        });
      else send({ id: m.id, error: { code: -32601, message: 'unknown method' } });
    });
    const engine = await client.request('engine', {}).catch((e: unknown) => e);
    expect(engine).toBeInstanceOf(EngineError);
    expect(engine).toMatchObject({ code: -32000, connectCode: 'not_found', message: 'no run 9' });
    const other = await client.request('other', {}).catch((e: unknown) => e);
    expect(other).toBeInstanceOf(RpcError);
    expect(other).not.toBeInstanceOf(EngineError);
    expect(other).toMatchObject({ code: -32601 });
  });

  it('answers a server request it has no handler for with method-not-found', async () => {
    const { client, seen, send } = wired(() => undefined);
    send({ id: 'cb', method: 'callback.invoke', params: { id: 'f', input: {} } });
    send({ id: 7, method: 'something/else', params: {} });
    send({ method: 'a/notification', params: {} });
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(seen).toEqual([
      {
        jsonrpc: '2.0',
        id: 'cb',
        error: { code: -32601, message: 'the SDK has no method callback.invoke' },
      },
      {
        jsonrpc: '2.0',
        id: 7,
        error: { code: -32601, message: 'the SDK has no method something/else' },
      },
    ]);
    expect(client.closed).toBe(false);
  });

  it('answers a served request with its result, null for undefined, while its own call waits', async () => {
    const { client, seen, send } = wired(() => undefined);
    client.serve('callback.invoke', async (params) => (params as { x?: number }).x);
    const own = client.request('engine/run', {});
    send({ id: 'vc:1', method: 'callback.invoke', params: { x: 3 } });
    send({ id: 'vc:2', method: 'callback.invoke', params: {} });
    await vi.waitFor(() => expect(seen).toHaveLength(3));
    expect(seen.slice(1)).toEqual([
      { jsonrpc: '2.0', id: 'vc:1', result: 3 },
      { jsonrpc: '2.0', id: 'vc:2', result: null },
    ]);
    send({ id: 1, result: 'done' });
    await expect(own).resolves.toBe('done');
  });

  it('answers a throw with -32000, the message and the stack under data', async () => {
    const { client, seen, send } = wired(() => undefined);
    client.serve('callback.invoke', async () => {
      throw new Error('total is wrong');
    });
    client.serve('other', () => Promise.reject('a bare string'));
    send({ id: 'vc:1', method: 'callback.invoke', params: {} });
    send({ id: 'vc:2', method: 'other', params: {} });
    await vi.waitFor(() => expect(seen).toHaveLength(2));
    expect(seen[0]).toEqual({
      jsonrpc: '2.0',
      id: 'vc:1',
      error: {
        code: -32000,
        message: 'total is wrong',
        data: { stack: expect.stringMatching(/^Error: total is wrong\n\s+at /) },
      },
    });
    expect(seen[1]).toEqual({
      jsonrpc: '2.0',
      id: 'vc:2',
      error: { code: -32000, message: 'a bare string' },
    });
  });

  it('answers -32000 when the answer is over the frame limit or not JSON, and stays up', async () => {
    const { client, seen, send } = wired(() => undefined);
    client.serve('big', async () => 'x'.repeat(MAX_MESSAGE));
    client.serve('cyclic', async () => {
      const a: { self?: unknown } = {};
      a.self = a;
      return a;
    });
    send({ id: 'vc:1', method: 'big', params: {} });
    send({ id: 'vc:2', method: 'cyclic', params: {} });
    await vi.waitFor(() => expect(seen).toHaveLength(2));
    expect(seen).toEqual([
      expect.objectContaining({
        id: 'vc:1',
        error: expect.objectContaining({ code: -32000, message: expect.stringMatching(/limit/) }),
      }),
      expect.objectContaining({
        id: 'vc:2',
        error: expect.objectContaining({
          code: -32000,
          message: expect.stringMatching(/circular/),
        }),
      }),
    ]);
    expect(client.closed).toBe(false);
  });

  it('aborts a served request on $/cancelRequest, never answers it, and never answers the cancel', async () => {
    const { client, seen, send } = wired(() => undefined);
    let aborted: unknown;
    client.serve('slow', (_, signal) => {
      signal.addEventListener('abort', () => (aborted = true));
      return new Promise((resolve) => setTimeout(() => resolve('late'), 50));
    });
    send({ id: 'vc:9', method: 'slow', params: {} });
    await new Promise((resolve) => setTimeout(resolve, 10));
    send({ method: '$/cancelRequest', params: { id: 'vc:9' } });
    send({ method: '$/cancelRequest', params: { id: 'vc:unknown' } });
    await new Promise((resolve) => setTimeout(resolve, 80));
    expect(aborted).toBe(true);
    expect(seen).toEqual([]);
    expect(client.closed).toBe(false);
  });

  it('aborts every served request when the connection fails', async () => {
    const { client, send } = wired(() => undefined);
    let reason: unknown;
    client.serve('slow', (_, signal) => {
      signal.addEventListener('abort', () => (reason = signal.reason));
      return new Promise(() => undefined);
    });
    send({ id: 'vc:1', method: 'slow', params: {} });
    await new Promise((resolve) => setTimeout(resolve, 10));
    client.fail(new ConnectionError('gone'));
    expect(reason).toBeInstanceOf(ConnectionError);
  });

  it('fails every request in flight when the stream breaks the framing or closes', async () => {
    const { client, toClient } = wired(() => undefined);
    const pending = client.request('x', {});
    toClient.write('Content-Length: x\r\n\r\n');
    await expect(pending).rejects.toThrow(/broke the framing: Content-Length is not a number/);
    await expect(client.request('y', {})).rejects.toBeInstanceOf(ConnectionError);

    const second = wired(() => undefined);
    const waiting = second.client.request('x', {});
    second.toClient.end();
    await expect(waiting).rejects.toThrow(/closed its output/);
  });

  it('warns of an error with a null id and keeps the connection, as only framing errors end it', async () => {
    const warned = vi.spyOn(process, 'emitWarning').mockImplementation(() => undefined);
    try {
      const { client } = wired((message, send) => {
        if (message.method === 'bad')
          send({ id: null, error: { code: -32700, message: 'not JSON' } });
        send({ id: message.id, result: message.method });
      });
      await expect(client.request('bad', {})).resolves.toBe('bad');
      expect(warned).toHaveBeenCalledWith('the sidecar refused a message: not JSON (-32700)', {
        code: 'VIBRANIUM_REFUSED',
      });
      await expect(client.request('later', {})).resolves.toBe('later');
      expect(client.closed).toBe(false);
    } finally {
      warned.mockRestore();
    }
  });

  it('fails on a body that is not JSON', async () => {
    const { client, toClient } = wired(() => undefined);
    const pending = client.request('x', {});
    toClient.write(Buffer.from('Content-Length: 3\r\n\r\n{x}'));
    await expect(pending).rejects.toThrow(/not JSON/);
  });
});
