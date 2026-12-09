#!/usr/bin/env node
// A stand-in for `vc sdk serve`: JSON-RPC 2.0 with Content-Length framing. FAKE_VC_MODE picks a
// misbehaviour: `major` (contract 2.0.0), `exit` (dies at once), `trickle` (one byte per write),
// `garbage` (bad framing), `callback` (asks the SDK for a tier-3 callback during a run),
// `refuse` (refuses `initialize` as vc does another major, and stays up), `badinit` (refuses it
// for another reason), `nullid` (answers the
// first engine request with a parse error whose id is null), `norelease` (`engine/release`
// fails). FAKE_VC_PID_FILE gets its pid. As vc does, past 64 calls running it answers busy
// (-32001), but for cancel and release; FAKE_VC_BUSY answers that many engine requests busy first.
// Programs follow D1046: a compile that gives a handle replaces the handles not pinned, at most 64 are pinned,
// and an unknown handle is `not_found`. FAKE_VC_RUN_DELAY_MS holds each run back that long. A run
// selecting `hang` waits for `engine/cancel` of its handle (after a bad event, with `malformed`).
// FAKE_VC_LOG_FILE logs each run, cancel, hung run's end and release, one JSON line each; a cancel
// answers FAKE_VC_CANCEL_ERROR's Connect code, once it has ended the run, when that is set.
import { appendFileSync, writeFileSync } from 'node:fs';

const log = (entry) => {
  if (process.env.FAKE_VC_LOG_FILE) appendFileSync(process.env.FAKE_VC_LOG_FILE, `${JSON.stringify(entry)}\n`);
};

const mode = process.env.FAKE_VC_MODE ?? '';
const argv = process.argv.slice(2);
if (process.env.FAKE_VC_PID_FILE) writeFileSync(process.env.FAKE_VC_PID_FILE, String(process.pid));
const MOST_PINNED = 64;
const programs = new Map();
let nextProgram = 0;
const engineError = (code, message) => ({ code: -32000, message, data: { code } });
const known = (handle) => {
  if (!programs.has(handle)) throw engineError('not_found', `this session holds no program \`${handle}\``);
};
const keep = (pin) => {
  for (const [handle, pinned] of programs) if (!pinned) programs.delete(handle);
  if (pin && programs.size >= MOST_PINNED) {
    throw engineError('resource_exhausted', `the session holds ${MOST_PINNED} pinned programs`);
  }
  const handle = `p${++nextProgram}`;
  programs.set(handle, pin);
  return handle;
};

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
const MOST_CALLS = 64;
let running = 0;
let busyLeft = Number(process.env.FAKE_VC_BUSY ?? 0);
let refusals = 0;
const busy = (id, reason) => send({ id, error: { code: -32001, message: `the server is busy: ${reason} (refusal ${++refusals})` } });
let pendingCallback;
const hanging = new Map();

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
    const checkOnly = lines.findIndex((line) => line.includes('CHECKONLY'));
    if (checkOnly >= 0) {
      const at = lines[checkOnly].indexOf('CHECKONLY');
      out.push({
        code: 'V2003',
        severity: 'SEVERITY_ERROR',
        message: 'a schedule selects no test',
        primary: { span: { file, startLine: checkOnly + 1, startColumn: at + 1, endLine: checkOnly + 1, endColumn: at + 10 } },
      });
    }
    if (text.includes('WARN')) {
      out.push({ code: 'V4001', severity: 'SEVERITY_WARNING', message: 'a convention', primary: { span: { file, startLine: 1, startColumn: 1 } } });
    }
  }
  return out;
};

const handlers = {
  'engine/compile': ({ overlay, pin }) => {
    const diagnostics = diagnosticsFor(overlay);
    // As fad60391: an error only a check finding gives (V2003 here) still leaves a program.
    const failed = diagnostics.some((d) => d.severity === 'SEVERITY_ERROR' && d.code !== 'V2003');
    return { program: failed ? '' : keep(pin === true), diagnostics, checked: Object.keys(overlay ?? {}).length, notices: [] };
  },
  'engine/release': ({ program }) => {
    log({ released: program });
    if (mode === 'norelease') throw engineError('internal', 'release failed');
    known(program);
    programs.delete(program);
    return {};
  },
  'engine/export': ({ program }) => {
    known(program);
    return { files: { 'services/x.test.yaml': `program ${program}\n` } };
  },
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
  'engine/cancel': (params) => {
    log({ cancel: params });
    const finish = hanging.get(params.run);
    if (!finish) throw engineError('not_found', `no run \`${params.run}\` is running`);
    hanging.delete(params.run);
    setImmediate(finish);
    const refusal = process.env.FAKE_VC_CANCEL_ERROR;
    if (refusal) throw engineError(refusal, `cancel refused: ${refusal}`);
    return {};
  },
  'engine/listRuns': () => ({ runs: [] }),
  'engine/getRun': ({ id }) => {
    if (id === '404') throw { code: -32000, message: 'no run 404', data: { code: 'not_found' } };
    return {};
  },
};

const run = (id, params) => {
  if (params.program) {
    try {
      known(params.program);
    } catch (error) {
      return send({ id, error });
    }
  }
  const event = (seq, body) => send({ method: 'engine/runEvent', params: { handle: params.handle ?? '', id, event: { event: { seq: String(seq), ...body } } } });
  if (params.selection?.ids?.includes('empty')) {
    send({ method: 'engine/runEvent', params: { handle: params.handle ?? '', id } });
    send({ method: 'engine/runEvent', params: { handle: params.handle ?? '', id, event: {} } });
    send({ method: 'engine/runEvent', params: { handle: params.handle ?? '', id, event: null } });
  }
  log({ ran: params.handle });
  event(1, { warned: { warning: { message: JSON.stringify(params) } } });
  if (params.selection?.ids?.includes('hang')) {
    if (params.selection.ids.includes('malformed')) event(2, { runStarted: { run: 'not a number' } });
    return void hanging.set(params.handle, () => {
      log({ finished: params.handle });
      event(3, { runFinished: { status: 'RUN_STATUS_CANCELLED', totals: {} } });
      send({ id, result: null });
    });
  }
  event(2, { futureKind: { x: 1 } });
  event(3, { runFinished: { status: params.selection?.ids?.includes('fails') ? 'RUN_STATUS_FAILED' : 'RUN_STATUS_PASSED', totals: { passed: 2 } } });
  event(4, { report: { exit: 0, seed: '7', notices: [] } });
  if (params.selection?.ids?.includes('rejects')) return send({ id, error: engineError('invalid_argument', 'no test rejects') });
  if (params.selection?.ids?.includes('malformed')) event(5, { runStarted: { run: 'not a number' } });
  send({ id, result: null });
};

const handle = (message) => {
  if (message.method === undefined) {
    if (message.id === 'cb-1' && pendingCallback) {
      const { id, params } = pendingCallback;
      pendingCallback = undefined;
      send({ method: 'engine/runEvent', params: { id, event: { event: { seq: '1', warned: { warning: { message: JSON.stringify(message.error) } } } } } });
      send({ id, result: null });
      void params;
    }
    return;
  }
  const { id, method, params } = message;
  if (method === 'initialize' && mode === 'refuse') {
    const given = params?.contractVersion;
    const reason = `this vc speaks engine contract 2.0.0 and the client ${given}: their major versions differ`;
    const data = { kind: 'contractVersion', server: '2.0.0', client: given };
    return send({ id, error: { code: -32602, message: reason, data } });
  }
  if (method === 'initialize' && mode === 'badinit') {
    return send({ id, error: { code: -32602, message: 'initialize needs a contractVersion' } });
  }
  if (method === 'initialize') {
    initialized = true;
    const contractVersion = mode === 'major' ? '2.0.0' : '1.0.0';
    return send({ id, result: { contractVersion, vcVersion: JSON.stringify({ argv, cwd: process.cwd() }) } });
  }
  if (!initialized) return send({ id, error: { code: -32002, message: 'initialize first' } });
  if (mode === 'nullid') return send({ id: null, error: { code: -32700, message: 'the message is not JSON' } });
  if (busyLeft > 0) {
    busyLeft -= 1;
    return busy(id, 'told to be');
  }
  if (running >= MOST_CALLS && method !== 'engine/release' && method !== 'engine/cancel') {
    return busy(id, `${MOST_CALLS} calls are running`);
  }
  if (method === 'engine/run') {
    if (mode === 'callback') {
      pendingCallback = { id, params };
      return send({ id: 'cb-1', method: 'callback.invoke', params: { id: 'fn-1', input: {} } });
    }
    const delay = Number(process.env.FAKE_VC_RUN_DELAY_MS ?? 0);
    if (delay > 0) {
      running += 1;
      return void setTimeout(() => {
        running -= 1;
        run(id, params);
      }, delay);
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
