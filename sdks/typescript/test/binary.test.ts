import { execFileSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { type Host, PLATFORMS, platformPackage, vcBinary } from '../src/rpc/binary.js';
import { SidecarError } from '../src/index.js';

const NPM = fileURLToPath(new URL('../npm/', import.meta.url));
const SDK = fileURLToPath(new URL('../', import.meta.url));

/** A host whose only installed package is `name`, unpacked in a temporary folder. */
function host(platform: string, arch: string, installed?: { name: string; bin?: string }): Host {
  const dir = mkdtempSync(join(tmpdir(), 'vc-platform-'));
  writeFileSync(join(dir, 'package.json'), '{}');
  if (installed?.bin) {
    mkdirSync(join(dir, 'bin'));
    writeFileSync(join(dir, 'bin', installed.bin), '');
  }
  return {
    platform,
    arch,
    packageJson: (name) => (name === installed?.name ? join(dir, 'package.json') : undefined),
  };
}

describe('the vc binary', () => {
  it('takes VIBRANIUM_BIN before an installed platform package', () => {
    const h = host('darwin', 'arm64', { name: '@v007m/vibranium-darwin-arm64', bin: 'vc' });
    expect(vcBinary({ VIBRANIUM_BIN: '/opt/vc' }, h)).toBe('/opt/vc');
  });

  it('runs the vc bundled in the platform package when VIBRANIUM_BIN is not set', () => {
    const h = host('linux', 'x64', { name: '@v007m/vibranium-linux-x64', bin: 'vc' });
    expect(vcBinary({}, h)).toBe(
      join(h.packageJson('@v007m/vibranium-linux-x64') ?? '', '../bin/vc'),
    );
  });

  it('runs vc.exe on Windows', () => {
    const h = host('win32', 'x64', { name: '@v007m/vibranium-win32-x64', bin: 'vc.exe' });
    expect(vcBinary({}, h)).toMatch(/bin[\\/]vc\.exe$/);
  });

  it('never looks on PATH: no package means an error naming the package', () => {
    expect(() => vcBinary({ PATH: '/usr/bin' }, host('darwin', 'x64'))).toThrow(
      /VIBRANIUM_BIN is not set and @v007m\/vibranium-darwin-x64 is not installed/,
    );
  });

  it('says when no vc is published for the host', () => {
    expect(() => vcBinary({}, host('freebsd', 'x64'))).toThrow(
      /no vc is published for freebsd-x64/,
    );
    expect(platformPackage({ platform: 'linux', arch: 'ia32' })).toBeUndefined();
  });

  it('fails when the platform package has no binary in it', () => {
    const h = host('linux', 'arm64', { name: '@v007m/vibranium-linux-arm64' });
    expect(() => vcBinary({}, h)).toThrow(SidecarError);
    expect(() => vcBinary({}, h)).toThrow(/is installed but has no/);
  });
});

describe('the platform package templates', () => {
  it('has one package per platform, each limited to its os and cpu', () => {
    const dirs = readdirSync(NPM).sort();
    expect(dirs).toEqual(PLATFORMS.map((key) => `vibranium-${key}`).sort());
    for (const key of PLATFORMS) {
      const [os, cpu] = key.split('-');
      const pkg = JSON.parse(readFileSync(join(NPM, `vibranium-${key}`, 'package.json'), 'utf8'));
      expect(pkg).toMatchObject({
        name: platformPackage({ platform: os as string, arch: cpu as string }),
        os: [os],
        cpu: [cpu],
        files: ['bin'],
        license: 'Apache-2.0',
      });
    }
  });
});

describe('release-prep', () => {
  it('sets every version and lists the platform packages as optionalDependencies', () => {
    const dir = mkdtempSync(join(tmpdir(), 'vc-release-'));
    cpSync(join(SDK, 'package.json'), join(dir, 'package.json'));
    cpSync(NPM, join(dir, 'npm'), { recursive: true });
    execFileSync(process.execPath, [join(SDK, 'scripts/release-prep.mjs'), '1.2.3'], { cwd: dir });
    const read = (path: string): Record<string, unknown> =>
      JSON.parse(readFileSync(join(dir, path), 'utf8')) as Record<string, unknown>;
    const sdk = read('package.json');
    expect(sdk['version']).toBe('1.2.3');
    expect(sdk['optionalDependencies']).toEqual(
      Object.fromEntries(PLATFORMS.map((key) => [`@v007m/vibranium-${key}`, '1.2.3'])),
    );
    for (const key of PLATFORMS) {
      expect(read(`npm/vibranium-${key}/package.json`)['version']).toBe('1.2.3');
    }
  });

  it('refuses a version that is not semver', () => {
    const run = (): unknown =>
      execFileSync(process.execPath, [join(SDK, 'scripts/release-prep.mjs'), 'v1'], {
        cwd: mkdtempSync(join(tmpdir(), 'vc-release-')),
        stdio: 'pipe',
      });
    expect(run).toThrow(/usage/);
  });
});
