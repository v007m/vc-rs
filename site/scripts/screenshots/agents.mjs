// Real agent calls for the Agents pictures: two MCP clients call `vc mcp`'s tools in the project,
// then each logged call is moved to a fixed place in the week that ends at `now`, so the usage chart
// has a week of days to show. Usage counts days on the server's own clock, so these times follow
// the real date, not the fixed morning of the stored runs.
import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { stopChild, vcEnv } from './project.mjs';

const DAY = 86_400_000;
const MINUTE = 60_000;
const PROFILE = { id: 'users.profile#getsAdaByName' };

/**
 * What each agent does: [tool, arguments, fails], repeated on the days in `days` (0 is today).
 * `fails` marks the calls meant to end in an error, such as a refusal; any other outcome stops the
 * capture, since the Usage picture's text counts on these.
 */
const AGENTS = [
  {
    name: 'claude-code',
    days: [6, 5, 3, 2, 1, 0],
    calls: [
      ['list_definitions', {}],
      ['query_history', { limit: 5 }],
      ['explain_failure', { test: PROFILE.id, run: '3' }],
      ['get_definition', PROFILE],
      ['run_tests', { ids: ['users.profile'] }, true],
    ],
  },
  {
    name: 'cursor',
    days: [4, 2, 0],
    calls: [
      ['search', { query: 'user' }],
      ['get_definition', { id: 'users#nope' }, true],
      ['check', {}],
    ],
  },
];

/**
 * Starts `vc mcp` in `project` as `agent` and resolves to a `call` and a `close` function. A request
 * still waiting when the process exits, or when it prints a line that is not JSON, is rejected.
 */
async function connect(vcBin, project, agent) {
  const child = spawn(vcBin, ['mcp'], { cwd: project, env: vcEnv(), stdio: ['pipe', 'pipe', 'inherit'] });
  const exited = new Promise((resolve) => {
    child.on('exit', resolve);
    child.on('error', resolve);
  });
  const waiting = new Map();
  const failAll = (reason) => {
    for (const { reject } of waiting.values()) reject(new Error(`vc mcp for ${agent} ${reason}`));
    waiting.clear();
  };
  child.on('error', (error) => failAll(`did not start: ${error.message}`));
  child.on('exit', (code) => failAll(`exited with ${code}`));
  createInterface({ input: child.stdout }).on('line', (line) => {
    let message;
    try {
      message = JSON.parse(line);
    } catch {
      failAll(`printed a line that is not JSON: ${line.slice(0, 120)}`);
      return;
    }
    waiting.get(message.id)?.resolve(message);
    waiting.delete(message.id);
  });
  let last = 0;
  const send = (message) => child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', ...message })}\n`);
  const request = (method, params) =>
    new Promise((resolve, reject) => {
      last += 1;
      waiting.set(last, { resolve, reject });
      send({ id: last, method, params });
    });
  const close = () => stopChild(child, exited, () => child.stdin.end());
  try {
    const hello = await request('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: agent, version: '1.0.0' } });
    if (hello.error) throw new Error(`vc mcp refused ${agent}: ${JSON.stringify(hello.error)}`);
  } catch (error) {
    await close();
    throw error;
  }
  send({ method: 'notifications/initialized' });
  return { call: (name, args) => request('tools/call', { name, arguments: args }), close };
}

/** Connects every agent; if one fails to connect, closes the others before throwing. */
async function connectAll(vcBin, project) {
  const settled = await Promise.allSettled(AGENTS.map((agent) => connect(vcBin, project, agent.name)));
  const failed = settled.find(({ status }) => status === 'rejected');
  if (!failed) return settled.map(({ value }) => value);
  await Promise.all(settled.filter(({ status }) => status === 'fulfilled').map(({ value }) => value.close()));
  throw failed.reason;
}

/** Makes one call and throws unless it ended as `fails` says it should. */
async function callTool(mcp, agent, [tool, args, fails = false]) {
  const reply = await mcp.call(tool, args);
  const failed = Boolean(reply.error ?? reply.result?.isError);
  if (failed !== fails) {
    const outcome = JSON.stringify(reply.error ?? reply.result).slice(0, 200);
    throw new Error(`${agent}'s ${tool} call ${fails ? 'should have failed' : 'failed'}: ${outcome}`);
  }
}

/**
 * When the `index`th of a day's `count` calls happened, `day` days before `now`: past days in the
 * morning, today in the last minutes, so the log's order and its times agree.
 */
function callTime(now, day, index, count) {
  const today = now - (now % DAY);
  if (day === 0) return Math.max(now - (count - index) * 3 * MINUTE, today + index * 1000);
  return today - day * DAY + 9 * 3_600_000 + index * 7 * MINUTE;
}

/**
 * Makes the agents' calls through `vc mcp` day by day, the oldest day first, then sets each logged
 * call's time. `now` is the minute the agent pictures are taken at; the browser's clock is held there.
 */
export async function agentCalls(vcBin, project, now) {
  const sessions = await connectAll(vcBin, project);
  const times = [];
  try {
    for (let day = 6; day >= 0; day -= 1) {
      const calls = AGENTS.flatMap((agent, index) => (agent.days.includes(day) ? agent.calls.map((call) => [sessions[index], agent.name, call]) : []));
      for (const [index, [mcp, agent, call]] of calls.entries()) {
        await callTool(mcp, agent, call);
        times.push(callTime(now, day, index, calls.length));
      }
    }
  } finally {
    await Promise.all(sessions.map((mcp) => mcp.close()));
  }
  const db = new DatabaseSync(join(project, '.vibranium/history.db'));
  try {
    // `vc ui` is still up and may write to the history; wait for its lock rather than fail.
    db.exec('PRAGMA busy_timeout = 5000');
    const ids = db.prepare('SELECT id FROM agent_actions ORDER BY id').all().map(({ id }) => id);
    if (ids.length !== times.length) throw new Error(`expected ${times.length} agent calls in the log, found ${ids.length}`);
    const update = db.prepare('UPDATE agent_actions SET at = ? WHERE id = ?');
    for (const [index, id] of ids.entries()) update.run(times[index], id);
  } finally {
    db.close();
  }
}
