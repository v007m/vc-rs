/**
 * The finished tutorial project (site/src/tutorial) as the page's runner can run it: the files the
 * browser has no way to run are left out, so every test in the map passes. The runner has no
 * WebSocket, SSE or gRPC, no secrets, no load command and reaches only `http://localhost:7421`.
 * The Rust test `the_playground_runs_the_tutorial_subset_like_vc_run` in
 * crates/apps/cli/tests/e2e/playground.rs applies the same cuts: change both together.
 */

const files = import.meta.glob<string>('~/tutorial/**/*', { query: '?raw', import: 'default', eager: true });

/** Files and folders the browser cannot run: streams, gRPC, load, CI and the secret schema. */
const LEFT_OUT = ['.github/', 'load/', 'services/chat/', 'services/events/', 'services/greeter/'];

const indentOf = (line: string): number => line.length - line.trimStart().length;

/** `text` without the block that starts at the line `header` and runs as long as its lines are indented deeper. */
export function without(text: string, header: string): string {
  const lines = text.split('\n');
  const at = lines.indexOf(header);
  if (at < 0) return text;
  let end = at + 1;
  while (end < lines.length && (lines[end].trim() === '' || indentOf(lines[end]) > indentOf(header))) end += 1;
  while (end > at + 1 && lines[end - 1].trim() === '') end -= 1;
  lines.splice(at, end - at);
  return lines.join('\n');
}

/** The finished project's files by project path, cut down to what the browser runs. */
function subset(): Record<string, string> {
  const project: Record<string, string> = {};
  for (const [key, text] of Object.entries(files)) {
    const path = key.slice(key.indexOf('/tutorial/') + '/tutorial/'.length);
    if (path.startsWith('.') || LEFT_OUT.some((left) => path.startsWith(left))) continue;
    project[path] = text;
  }
  const config = project['vibranium.config.yaml'];
  if (config) project['vibranium.config.yaml'] = without(without(config, '  - id: demoClient'), 'secrets:');
  const session = project['services/auth/session.test.yaml'];
  if (session) project['services/auth/session.test.yaml'] = without(session, '  - id: readsMeWithClientToken');
  return project;
}

export const tutorial: Record<string, string> = subset();
