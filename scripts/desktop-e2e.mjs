#!/usr/bin/env node
// The desktop app's smoke e2e (#98, D1610, D1745): starts tauri-driver, has it launch vc-desktop on
// a new project of one config file, and checks that the window signs in and shows the web UI: the
// page at /client of 127.0.0.1, titled "API client · Vibranium", with the Spaces rail. It speaks
// WebDriver over plain HTTP, so it needs no package. The launch URL holds the one-time token, so a
// failure prints only the page's path, never its URL (D1593).
// Usage: desktop-e2e.mjs <vc-desktop binary>. NATIVE_DRIVER names msedgedriver.exe on Windows; on
// Linux tauri-driver finds WebKitWebDriver on the PATH.
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const driverUrl = 'http://127.0.0.1:4444';
const startMs = 30_000;
const loadMs = 90_000;
const pollMs = 500;
const title = 'API client · Vibranium';
const page = /^http:\/\/127\.0\.0\.1:\d+\/client$/;
const rail = 'nav[aria-label="Spaces"]';

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

async function call(method, path, body) {
  const response = await fetch(`${driverUrl}${path}`, {
    method,
    headers: { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const reply = await response.json().catch(() => ({}));
  return { ok: response.ok, value: reply.value };
}

async function until(what, ms, probe) {
  const deadline = Date.now() + ms;
  let last;
  while (Date.now() < deadline) {
    last = await probe().catch((error) => ({ seen: String(error) }));
    if (last.done) return;
    await sleep(pollMs);
  }
  throw new Error(`${what} within ${ms / 1000} s; last seen: ${last?.seen ?? 'nothing'}`);
}

function startDriver() {
  const args = process.env.NATIVE_DRIVER ? ['--native-driver', process.env.NATIVE_DRIVER] : [];
  return spawn('tauri-driver', args, { stdio: ['ignore', 'inherit', 'inherit'] });
}

function project() {
  const folder = mkdtempSync(join(tmpdir(), 'vc-desktop-e2e-'));
  writeFileSync(join(folder, 'vibranium.config.yaml'), 'syntaxVersion: 2\n');
  return folder;
}

async function shown(session) {
  const [url, named, found] = await Promise.all([
    call('GET', `/session/${session}/url`),
    call('GET', `/session/${session}/title`),
    call('POST', `/session/${session}/element`, { using: 'css selector', value: rail }),
  ]);
  const path = typeof url.value === 'string' ? new URL(url.value).pathname : '?';
  const done = page.test(url.value ?? '') && named.value === title && found.ok;
  return { done, seen: `path ${path}, title "${named.value}", rail ${found.ok ? 'shown' : 'missing'}` };
}

async function smoke(binary, folder) {
  await until('tauri-driver did not answer', startMs, async () => {
    const status = await call('GET', '/status');
    return { done: status.ok, seen: 'no status' };
  });
  const options = { application: resolve(binary), args: [folder] };
  const created = await call('POST', '/session', { capabilities: { alwaysMatch: { 'tauri:options': options } } });
  const session = created.value?.sessionId;
  if (!session) throw new Error(`no session: ${JSON.stringify(created.value?.message ?? created.value)}`);
  try {
    await until('the window did not show the web UI', loadMs, () => shown(session));
  } finally {
    await call('DELETE', `/session/${session}`).catch(() => undefined);
  }
}

const binary = process.argv[2];
if (!binary) {
  console.error('usage: desktop-e2e.mjs <vc-desktop binary>');
  process.exit(2);
}
const driver = startDriver();
const folder = project();
try {
  await smoke(binary, folder);
  console.log('desktop e2e: the window shows the web UI at /client');
} catch (error) {
  console.error(`desktop e2e: ${error.message}`);
  process.exitCode = 1;
} finally {
  driver.kill();
  rmSync(folder, { recursive: true, force: true });
}
