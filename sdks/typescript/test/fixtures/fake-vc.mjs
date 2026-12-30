#!/usr/bin/env node
// A stand-in for `vc sdk serve`: JSON-RPC 2.0 with Content-Length framing. FAKE_VC_MODE picks a
// misbehaviour: `major` (contract 2.0.0), `exit` (dies at once), `trickle` (one byte per write),
// `garbage` (bad framing at once), `badframe` (bad framing in answer to the first engine request), `callback` (a run invokes each `callback:<id>` its program's overlay
// holds, or `missing` when there is none, then warns the answers as JSON; selecting `timeout`
// sends `$/cancelRequest` for each after 50 ms instead of waiting, as D1073 does),
// `refuse` (refuses `initialize` as vc does another major, and stays up), `badinit` (refuses it
// for another reason), `nullid` (sends a parse error whose id is null before it answers each
// engine request), `norelease` (`engine/release`
// fails). FAKE_VC_PID_FILE gets its pid. As vc does, past 64 calls running it answers busy
// (-32001), but for cancel and release; FAKE_VC_BUSY answers that many engine requests busy first.
// Programs follow D1046: a compile that gives a handle replaces the handles not pinned, at most 64 are pinned,
// and an unknown handle is `not_found`. FAKE_VC_RUN_DELAY_MS holds each run back that long. A run
// selecting `hang` waits for `engine/cancel` of its handle (after a bad event, with `malformed`).
// FAKE_VC_LOG_FILE logs each run, cancel, hung run's end and release, one JSON line each; a cancel
// answers FAKE_VC_CANCEL_ERROR's Connect code, once it has ended the run, when that is set (`exit`
// dies instead of answering).
// With FAKE_VC_EXPORT=echo, `engine/export` gives the program's overlay back, cut as D1075 cuts:
// a test holding `callback:` goes, an api file holding one goes whole, and so does a test file
// left with no test; each cut is listed in `runnerOnly`. With FAKE_VC_TESTS=1, `engine/plan` and
// `engine/run` plan and run the project's tests as fake-tests.mjs says.
import { appendFileSync, writeFileSync } from 'node:fs';
import { isSeq, parseDocument } from 'yaml';
import { instances, planned, result } from './fake-tests.mjs';

/** The summary a run of `summarised` reduces: one cell whose gate failed. */
const SUMMARY = {
  test: 'a.b#summarised',
  status: 'SUMMARY_STATUS_FAILED',
  cells: [{ label: '', entries: [{ label: 'fits', stats: [{ reducer: 'passRate', value: 0.5 }] }], gates: [{ target: 'scores.fits.passRate', verdict: 'GATE_VERDICT_FAIL' }] }],
};

/** The conversation a run of `looped` reports: `lookupOrder`, then the answer. */
const CONVERSED = {
  action: { index: 3, label: 'chat' },
  owner: { label: 'a.b#asks', instance: 0 },
  transcript: {
    stopped: 'answered',
    elapsedMs: '40',
    opening: 'where is 4411',
    turns: [
      { text: '', finishReason: 'tool_calls', tools: [{ name: 'lookupOrder', args: '{"q":"4411"}', result: '"shipped"', kind: 'result' }] },
      { text: 'done: shipped', finishReason: 'stop' },
    ],
  },
};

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
const awaiting = new Map();
const overlays = new Map();
let nextCallback = 0;
const hanging = new Map();

const diagnosticsFor = (overlay) => {
  const out = [];
  for (const [file, text] of Object.entries(overlay ?? {})) {
    const lines = text.split('\n');
    lines.forEach((line, index) => {
      const at = line.indexOf('BROKEN');
      if (at < 0) return;
      // The fix replaces the BROKEN scalar whole, by UTF-8 byte offsets, as vc's fixes do.
      const start = Buffer.byteLength(lines.slice(0, index).map((l) => `${l}\n`).join('') + line.slice(0, at));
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
        fixes: [{ title: 'use users#get', certain: true, edits: [{ file, start, end: start + 6, newText: 'users#get' }] }],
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

const callbackIds = (text) => [...text.matchAll(/callback:([A-Za-z0-9_.-]+)/g)].map((m) => m[1]);
const fileIdOf = (path) =>
  path.replace(/^\.vibranium\/build\/ts\/(?:services\/)?/, '').replace(/\.test\.yaml$/, '').replaceAll('/', '.');

/** One overlay file as D1075 exports it: its text, or undefined when it is cut whole. */
function cutFile(path, text, runnerOnly) {
  if (!text.includes('callback:')) return text;
  const doc = parseDocument(text);
  const tests = doc.get('tests');
  if (!path.endsWith('.test.yaml') || !isSeq(tests)) {
    runnerOnly.push({ path, test: '', callbacks: callbackIds(text) });
    return undefined;
  }
  tests.items = tests.items.filter((item) => {
    const callbacks = callbackIds(JSON.stringify(item.toJSON()));
    if (callbacks.length === 0) return true;
    runnerOnly.push({ path, test: `${fileIdOf(path)}#${item.get('id')}`, callbacks });
    return false;
  });
  if (tests.items.length > 0) return String(doc);
  runnerOnly.push({ path, test: '', callbacks: [] });
  return undefined;
}

function echoExport(overlay) {
  const files = {};
  const runnerOnly = [];
  for (const [path, text] of Object.entries(overlay)) {
    const kept = cutFile(path, text, runnerOnly);
    if (kept !== undefined) files[path] = kept;
  }
  return { files, runnerOnly };
}

const handlers = {
  'engine/compile': ({ overlay, pin }) => {
    const diagnostics = diagnosticsFor(overlay);
    // As fad60391: an error only a check finding gives (V2003 here) still leaves a program.
    const failed = diagnostics.some((d) => d.severity === 'SEVERITY_ERROR' && d.code !== 'V2003');
    const program = failed ? '' : keep(pin === true);
    if (program) overlays.set(program, overlay ?? {});
    return { program, diagnostics, checked: Object.keys(overlay ?? {}).length, notices: [] };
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
    if (process.env.FAKE_VC_EXPORT === 'echo') return echoExport(overlays.get(program) ?? {});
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
    if (refusal === 'exit') process.exit(0);
    if (refusal) throw engineError(refusal, `cancel refused: ${refusal}`);
    return {};
  },
  'engine/plan': (params) => {
    if (params.program) known(params.program);
    const found = instances(overlays.get(params.program) ?? {}, params);
    return { line: `${found.length} instances`, instances: found.length, planned: found.map(planned) };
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
  if (process.env.FAKE_VC_TESTS === '1') {
    log({ ran: params.handle, ids: params.selection?.ids ?? [] });
    const ran = instances(overlays.get(params.program) ?? {}, params).map((item) => ({ instance: item.instance, test: result(item) }));
    ran.forEach((finished, n) => event(n + 1, { testFinished: finished }));
    const failed = ran.some(({ test }) => test.status === 'TEST_STATUS_FAILED');
    event(ran.length + 1, { runFinished: { status: failed ? 'RUN_STATUS_FAILED' : 'RUN_STATUS_PASSED', totals: {} } });
    return send({ id, result: null });
  }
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
  const summarised = params.selection?.ids?.includes('summarised');
  const looped = params.selection?.ids?.includes('looped');
  event(2, summarised ? { summaryFinished: { summary: SUMMARY } } : looped ? { conversed: CONVERSED } : { futureKind: { x: 1 } });
  const totals = summarised ? { passed: 2, summariesFailed: 1 } : { passed: 2 };
  event(3, { runFinished: { status: params.selection?.ids?.includes('fails') || summarised ? 'RUN_STATUS_FAILED' : 'RUN_STATUS_PASSED', totals } });
  event(4, { report: { exit: 0, seed: '7', notices: [] } });
  if (params.selection?.ids?.includes('rejects')) return send({ id, error: engineError('invalid_argument', 'no test rejects') });
  if (params.selection?.ids?.includes('malformed')) event(5, { runStarted: { run: 'not a number' } });
  send({ id, result: null });
};

// Invokes the program's callbacks one at a time, then warns their answers and ends the run.
const callbacks = async (id, params) => {
  const text = Object.values(overlays.get(params.program) ?? {}).join('\n');
  const named = [...new Set([...text.matchAll(/callback:([A-Za-z0-9_.-]+)/g)].map((m) => m[1]))];
  const answers = [];
  for (const [n, name] of (named.length > 0 ? named : ['missing']).entries()) {
    const request = `vc:${++nextCallback}`;
    const answer = new Promise((resolve) => awaiting.set(request, resolve));
    send({ id: request, method: 'callback.invoke', params: { id: name, input: { vars: { n } } } });
    if (params.selection?.ids?.includes('timeout')) {
      await new Promise((resolve) => setTimeout(resolve, 50));
      awaiting.delete(request);
      send({ method: '$/cancelRequest', params: { id: request } });
      answers.push({ cancelled: name });
    } else {
      answers.push(await answer);
    }
  }
  await new Promise((resolve) => setTimeout(resolve, 100));
  const event = (seq, body) => send({ method: 'engine/runEvent', params: { handle: params.handle ?? '', id, event: { event: { seq: String(seq), ...body } } } });
  event(1, { warned: { warning: { message: JSON.stringify(answers) } } });
  event(2, { runFinished: { status: 'RUN_STATUS_PASSED', totals: {} } });
  send({ id, result: null });
};

const handle = (message) => {
  if (message.method === undefined) {
    const answered = awaiting.get(message.id);
    awaiting.delete(message.id);
    // An answer to a request vc gave up on is dropped, as vc drops it; the log shows it came.
    if (!answered && String(message.id).startsWith('vc:')) log({ late: message.id });
    answered?.(message.error ? { error: message.error } : { result: message.result });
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
  if (mode === 'badframe') return void process.stdout.write('Content-Length: nope\r\n\r\n{}');
  if (mode === 'nullid') send({ id: null, error: { code: -32700, message: 'the message is not JSON' } });
  if (busyLeft > 0) {
    busyLeft -= 1;
    return busy(id, 'told to be');
  }
  if (running >= MOST_CALLS && method !== 'engine/release' && method !== 'engine/cancel') {
    return busy(id, `${MOST_CALLS} calls are running`);
  }
  if (method === 'engine/run') {
    if (mode === 'callback') return void callbacks(id, params);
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
