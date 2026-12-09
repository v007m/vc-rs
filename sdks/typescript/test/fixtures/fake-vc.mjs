#!/usr/bin/env node
// A stand-in for `vc sdk serve`: JSON-RPC 2.0 with Content-Length framing. FAKE_VC_MODE picks a
// misbehaviour: `major` (contract 2.0.0), `exit` (dies at once), `trickle` (one byte per write),
// `garbage` (bad framing), `callback` (asks the SDK for a tier-3 callback during a run).
const mode = process.env.FAKE_VC_MODE ?? '';
const argv = process.argv.slice(2);

if (mode === 'exit') {
  process.stderr.write('boom: no project here\n');
  process.exit(3);
}

const write = (bytes) => {
  if (mode !== 'trickle') return process.stdout.write(bytes);
  for (const byte of bytes) process.stdout.write(Buffer.from([byte]));
};
const send = (message) => {
  const body = Buffer.from(JSON.stringify({ jsonrpc: '2.0', ...message }), 'utf8');
  write(Buffer.concat([Buffer.from(`Content-Length: ${body.length}\r\n\r\n`), body]));
};

let initialized = false;
let pendingCallback;

const diagnosticsFor = (overlay) => {
  const out = [];
  for (const [file, text] of Object.entries(overlay ?? {})) {
    const lines = text.split('\n');
    lines.forEach((line, index) => {
      const at = line.indexOf('BROKEN');
      if (at < 0) return;
      out.push({
        code: 'V2001',
        severity: 'SEVERITY_ERROR',
        message: 'unknown api BROKEN',
        primary: {
          span: { file, startLine: index + 1, startColumn: at + 1, endLine: index + 1, endColumn: at + 7 },
          text: 'no api has this ID',
        },
        secondary: [{ span: { file: 'services/users/users.api.yaml', startLine: 4, startColumn: 3 }, text: 'apis are here' }],
        notes: ['IDs are case-sensitive'],
        help: ['call an api that exists'],
        fixes: [{ title: 'use users#get', certain: true, edits: [{ file, start: 1, end: 2, newText: 'users#get' }] }],
      });
    });
    if (text.includes('WARN')) {
      out.push({ code: 'V4001', severity: 'SEVERITY_WARNING', message: 'a convention', primary: { span: { file, startLine: 1, startColumn: 1 } } });
    }
  }
  return out;
};

const handlers = {
  'engine/compile': ({ overlay }) => {
    const diagnostics = diagnosticsFor(overlay);
    const failed = diagnostics.some((d) => d.severity === 'SEVERITY_ERROR');
    return { program: failed ? '' : 'prog-1', diagnostics, checked: Object.keys(overlay ?? {}).length, notices: [] };
  },
  'engine/release': () => ({}),
  'engine/export': ({ program }) => ({ files: { 'services/x.test.yaml': `program ${program}\n` } }),
  'engine/call': (params) => ({
    exit: params.api === 'users#fails' ? 1 : 0,
    text: `called ${params.api} with ${JSON.stringify(params)}`,
    responseJson:
      params.api === 'users#fails'
        ? 'not json'
        : JSON.stringify({ status: 201, headers: {}, body: { id: 'u1' }, timing: { total: 1 } }),
    saved: [{ name: 'userId', from: 'users#create', value: 'u1' }],
    notices: ['a notice'],
    checks: [],
  }),
  'engine/listRuns': () => ({ runs: [] }),
  'engine/getRun': ({ id }) => {
    if (id === '404') throw { code: -32000, message: 'no run 404', data: { code: 'not_found' } };
    return {};
  },
};

const run = (id, params) => {
  const event = (seq, body) => send({ method: 'engine/runEvent', params: { handle: params.handle ?? '', id, event: { seq: String(seq), ...body } } });
  event(1, { warned: { warning: { message: JSON.stringify(params) } } });
  event(2, { futureKind: { x: 1 } });
  event(3, { runFinished: { status: params.selection?.ids?.includes('fails') ? 'RUN_STATUS_FAILED' : 'RUN_STATUS_PASSED', totals: { passed: 2 } } });
  event(4, { report: { exit: 0, seed: '7', notices: [] } });
  if (params.selection?.ids?.includes('malformed')) event(5, { runStarted: { run: 'not a number' } });
  send({ id, result: null });
};

const handle = (message) => {
  if (message.method === undefined) {
    if (message.id === 'cb-1' && pendingCallback) {
      const { id, params } = pendingCallback;
      pendingCallback = undefined;
      send({ method: 'engine/runEvent', params: { id, event: { seq: '1', warned: { warning: { message: JSON.stringify(message.error) } } } } });
      send({ id, result: null });
      void params;
    }
    return;
  }
  const { id, method, params } = message;
  if (method === 'initialize') {
    initialized = true;
    const contractVersion = mode === 'major' ? '2.0.0' : '1.0.0';
    return send({ id, result: { contractVersion, vcVersion: JSON.stringify({ argv, cwd: process.cwd() }) } });
  }
  if (!initialized) return send({ id, error: { code: -32002, message: 'initialize first' } });
  if (method === 'engine/run') {
    if (mode === 'callback') {
      pendingCallback = { id, params };
      return send({ id: 'cb-1', method: 'callback.invoke', params: { id: 'fn-1', input: {} } });
    }
    return run(id, params);
  }
  const handler = handlers[method];
  if (!handler) return send({ id, error: { code: -32601, message: `unknown method ${method}` } });
  try {
    send({ id, result: handler(params ?? {}) });
  } catch (error) {
    send({ id, error });
  }
};

if (mode === 'garbage') {
  process.stdin.once('data', () => process.stdout.write('Content-Length: nope\r\n\r\n{}'));
}

let buffer = Buffer.alloc(0);
process.stdin.on('data', (chunk) => {
  if (mode === 'garbage') return;
  buffer = Buffer.concat([buffer, chunk]);
  for (;;) {
    const end = buffer.indexOf('\r\n\r\n');
    if (end < 0) return;
    const length = Number(/Content-Length: (\d+)/i.exec(buffer.subarray(0, end).toString())?.[1]);
    if (buffer.length < end + 4 + length) return;
    const body = buffer.subarray(end + 4, end + 4 + length).toString('utf8');
    buffer = buffer.subarray(end + 4 + length);
    handle(JSON.parse(body));
  }
});
process.stdin.on('end', () => process.exit(0));
