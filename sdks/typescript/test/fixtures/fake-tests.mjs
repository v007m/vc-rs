// The test files a fake vc plans and runs with FAKE_VC_TESTS=1: the `*.test.yaml` files under the
// project (but `.vibranium/` and `node_modules/`) and the program's overlay. A test instance passes,
// unless its ID starts with `fails` (a failed status check at its `id:` line, with an exchange)
// or `skips` (skipped). Rows come from `examples`, labelled as vc labels them.
import { readFileSync, readdirSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { isSeq, parseDocument } from 'yaml';

const fileIdOf = (path) =>
  path
    .replace(/^\.vibranium\/build\/ts\//, '')
    .replace(/^services\//, '')
    .replace(/\.test\.yaml$/, '')
    .replaceAll('/', '.');

function onDisk(root) {
  const files = {};
  const walk = (dir) => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      if (entry.name.startsWith('.') || entry.name === 'node_modules') continue;
      const path = join(dir, entry.name);
      if (entry.isDirectory()) walk(path);
      else if (entry.name.endsWith('.test.yaml')) files[relative(root, path).split(sep).join('/')] = readFileSync(path, 'utf8');
    }
  };
  walk(root);
  return files;
}

// `test:n` is the test's n-th instance, from 1, rows outermost (as vc's planner counts).
const picked = (ids, file, test, slot) =>
  ids.length === 0 || ids.some((id) => id === file || id === test || id === `${test}:${slot + 1}`);

/** Every selected instance, in file and test order. */
export function instances(overlay, request) {
  const files = { ...onDisk(process.cwd()), ...overlay };
  const ids = request.selection?.ids ?? [];
  const repeats = request.repeat ?? 1;
  const out = [];
  for (const path of Object.keys(files).sort()) {
    const text = files[path];
    const tests = parseDocument(text).get('tests');
    if (!path.endsWith('.test.yaml') || !isSeq(tests)) continue;
    const file = fileIdOf(path);
    for (const item of tests.items) {
      const id = String(item.get('id'));
      const test = `${file}#${id}`;
      const examples = item.get('examples');
      const rows = isSeq(examples) ? examples.items.map((_, n) => n) : [undefined];
      const lineIndex = text.split('\n').findIndex((line) => line.includes(`id: ${id}`));
      const column = text.split('\n')[lineIndex].indexOf('id:') + 1;
      let slot = 0;
      for (const row of rows) {
        for (let repeat = 0; repeat < repeats; repeat += 1, slot += 1) {
          if (!picked(ids, file, test, slot)) continue;
          const tags = [row === undefined ? '' : `row ${row + 1}`, repeats > 1 ? `repeat ${repeat + 1}` : ''].filter(Boolean);
          const label = tags.length > 0 ? `${test} [${tags.join(', ')}]` : test;
          out.push({ instance: out.length + 1, test, label, exampleRow: row, repeatIndex: repeat, path, id, line: lineIndex + 1, column });
        }
      }
    }
  }
  return out;
}

export const planned = ({ instance, test, label, exampleRow, repeatIndex }) => ({ instance, test, label, exampleRow, repeatIndex });

/** The results.v1 Test an instance ends with. */
export function result(item) {
  const base = { id: item.test, label: item.label, exampleRow: item.exampleRow, repeatIndex: item.repeatIndex, attempts: 1, durationMs: 3 };
  if (item.id.startsWith('skips')) return { ...base, status: 'TEST_STATUS_SKIPPED', reason: 'not today' };
  if (!item.id.startsWith('fails')) return { ...base, status: 'TEST_STATUS_PASSED' };
  const span = { file: item.path, startLine: item.line, startColumn: item.column, endLine: item.line, endColumn: item.column + 3 };
  return {
    ...base,
    status: 'TEST_STATUS_FAILED',
    failure: { action: 'call users#get', code: 'V5101', message: 'status 500 is not 200' },
    checks: [
      { kind: 'CHECK_KIND_STATUS', origin: item.test, span: { file: item.path, startLine: 1, startColumn: 1 }, passed: true, expected: '"2xx"', actual: '500' },
      { kind: 'CHECK_KIND_STATUS', origin: item.test, span, passed: false, expected: '200', actual: '500', code: 'V5101' },
      { kind: 'CHECK_KIND_BODY', target: '$.name', origin: item.test, span, passed: false, expected: '"Ann"', actual: '"Bob"', diff: '- "Ann"\n+ "Bob"' },
    ],
    exchanges: [
      {
        action: 'call users#get',
        api: 'users#get',
        method: 'GET',
        url: 'http://localhost:9/users/1',
        status: 500,
        timing: { firstByteMs: 1, totalMs: 2 },
        requestHeaders: [{ name: 'authorization', value: '••••' }],
        responseHeaders: [{ name: 'content-type', value: 'application/json' }],
        responseBody: Buffer.from('{"name":"Bob"}').toString('base64'),
      },
    ],
  };
}
