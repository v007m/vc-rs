import { spawn } from 'node:child_process';
import { type Answer, type Buffers, DIAGNOSED, answerOf } from './answer.js';

/** One `vibranium-sdk diagnose` run. */
export interface ChildRequest {
  readonly node: string;
  readonly script: string;
  readonly root: string;
  readonly buffers: Buffers;
  readonly timeoutMs: number;
  readonly signal?: AbortSignal;
}

/** Runs one check, a seam for tests. */
export type RunChild = (request: ChildRequest) => Promise<Answer>;

/** The most of the child's stderr an error keeps. */
const STDERR_KEPT = 2_000;

/** The line the answer is on: the prefix may follow output a module left without a newline. */
const answerLine = (text: string): boolean => text.includes(DIAGNOSED);

/** The answer on the child's prefixed line, or why there is none. */
function answerIn(root: string, stdout: string, why: string): Answer {
  const line = stdout.split('\n').find(answerLine);
  if (line === undefined) return { root, error: why };
  let parsed: unknown;
  try {
    parsed = JSON.parse(line.slice(line.indexOf(DIAGNOSED) + DIAGNOSED.length));
  } catch {
    return { root, error: 'vibranium-sdk diagnose printed an answer that is not JSON' };
  }
  return answerOf(parsed, root);
}

/**
 * Runs `<node> <script> diagnose` in the root with no shell, the buffers on its stdin, and gives
 * its answer (D1870) as soon as the answer's line is whole; the child is killed then, so a module
 * that leaves a timer or server open cannot hold it. A child past `timeoutMs`, or one whose
 * signal aborts, is killed.
 */
export const runDiagnose: RunChild = (request) =>
  new Promise((resolve) => {
    const { node, script, root, buffers, timeoutMs, signal } = request;
    const child = spawn(node, [script, 'diagnose'], { cwd: root, shell: false, windowsHide: true });
    let [stdout, stderr] = ['', ''];
    let done = false;
    const finish = (answer: Answer) => {
      if (done) return;
      done = true;
      clearTimeout(timer);
      signal?.removeEventListener('abort', abort);
      resolve(answer);
    };
    const kill = (why: string) => {
      child.kill('SIGKILL');
      finish({ root, error: why });
    };
    const abort = () => kill('the check was cancelled');
    const timer = setTimeout(
      () => kill(`vibranium-sdk diagnose ran past ${timeoutMs} ms`),
      timeoutMs,
    );
    signal?.addEventListener('abort', abort);
    if (signal?.aborted) abort();
    child.stdout.setEncoding('utf8').on('data', (chunk: string) => {
      stdout += chunk;
      const lines = stdout.split('\n');
      const at = lines.findIndex(answerLine);
      if (at < 0 || at === lines.length - 1) return;
      child.kill('SIGKILL');
      finish(answerIn(root, stdout, ''));
    });
    child.stderr.setEncoding('utf8').on('data', (chunk: string) => {
      stderr = (stderr + chunk).slice(-STDERR_KEPT);
    });
    child.on('error', (error) => finish({ root, error: `cannot run ${node}: ${error.message}` }));
    child.on('close', (code) => {
      const why = `vibranium-sdk diagnose exited ${code}${stderr.trim() ? `: ${stderr.trim()}` : ''}`;
      finish(answerIn(root, stdout, why));
    });
    child.stdin.on('error', () => undefined);
    child.stdin.end(JSON.stringify({ buffers }));
  });
