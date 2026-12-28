import { describe, expect, it, vi } from 'vitest';
import type { ScratchSecretsPort } from '#lib/settings/scratchSecrets.svelte.ts';
import type { SchemaPort } from '#lib/settings/secrets.svelte.ts';
import {
  NAME_LIMIT,
  keychainSink,
  lockable,
  schemaSink,
  secretNameProblem,
  secretRef,
  upperSnake,
  workspaceSink,
  type SecretSink,
} from './secretSink.ts';

function keychain(names: string[] = []) {
  const port: ScratchSecretsPort = {
    list: vi.fn(async () => ({
      entries: names.map((name) => ({ name, stored: true })),
      lifetime: '',
    })),
    set: vi.fn(async () => {}),
    remove: vi.fn(async () => ({ removed: [], kept: [] })),
  };
  return port;
}

function schema(text: string, digest: string | null = 'd1') {
  const port: SchemaPort = {
    read: vi.fn(async () => (digest === null ? { text } : { text, digest })),
    write: vi.fn(async () => ({ digest: 'd2', problems: 0 })),
  };
  return port;
}

describe('secret names', () => {
  it('writes a reference and upper-snakes a header or field name', () => {
    expect(secretRef('SHOP_TOKEN')).toBe('${secret.SHOP_TOKEN}');
    expect(upperSnake('x-api-key')).toBe('X_API_KEY');
    expect(upperSnake('clientSecret')).toBe('CLIENT_SECRET');
    expect(upperSnake('Authorization')).toBe('AUTHORIZATION');
    expect(upperSnake('2fa token')).toBe('_2FA_TOKEN');
    expect(upperSnake('--')).toBe('');
  });

  it('refuses a bad or too long name, and a stored one only where values are kept (D1843)', () => {
    const bad = 'Use letters, digits and _, not starting with a digit: SHOP_TOKEN.';
    expect(secretNameProblem('1TOKEN', [], 'values')).toBe(bad);
    expect(secretNameProblem('A-B', [], 'names')).toBe(bad);
    expect(secretNameProblem('', [], 'names')).toBe(bad);
    expect(secretNameProblem('A'.repeat(NAME_LIMIT + 1), [], 'values')).toBe(bad);
    expect(secretNameProblem('A'.repeat(NAME_LIMIT), [], 'values')).toBeUndefined();
    expect(secretNameProblem('TOKEN', ['TOKEN'], 'values')).toBe(
      'TOKEN is a Scratch Pad secret already: pick another name, or replace its value in Your settings.',
    );
    expect(secretNameProblem('TOKEN', ['TOKEN'], 'names')).toBeUndefined();
  });

  it('locks only a typed value: not empty, masked or a template', () => {
    expect(lockable('tok-1')).toBe(true);
    expect(lockable('  ')).toBe(false);
    expect(lockable('••••')).toBe(false);
    expect(lockable('${secret.TOKEN}')).toBe(false);
    expect(lockable('Bearer ${var.token}')).toBe(false);
  });
});

describe('keychainSink', () => {
  it('lists the stored names and stores each value in order', async () => {
    const port = keychain(['OLD']);
    const sink = keychainSink(port);
    expect(sink.holds).toBe('values');
    expect(await sink.names()).toEqual(['OLD']);
    const said = await sink.keep([
      { name: 'A', value: 'v-1' },
      { name: 'B', value: 'v-2' },
    ]);
    expect(vi.mocked(port.set).mock.calls).toEqual([
      ['A', 'v-1'],
      ['B', 'v-2'],
    ]);
    expect(said).toBe('Stored A, B in your OS keychain.');
  });
});

describe('schemaSink', () => {
  it('declares only the new names in .env.schema, over its digest, and sends no value', async () => {
    const port = schema('# shop\nOLD=\n');
    const sink = schemaSink(port);
    expect(sink.holds).toBe('names');
    expect(await sink.names()).toEqual(['OLD']);
    const said = await sink.keep([
      { name: 'OLD', value: '' },
      { name: 'NEW', value: '' },
    ]);
    expect(port.write).toHaveBeenCalledWith('# shop\nOLD=\nNEW=\n', 'd1');
    expect(said).toBe(
      'Declared NEW in .env.schema. Set OLD, NEW in .env or your secrets provider.',
    );
  });

  it('writes nothing when every name is declared already', async () => {
    const port = schema('OLD=\n');
    expect(await schemaSink(port).keep([{ name: 'OLD', value: '' }])).toBe(
      'Set OLD in .env or your secrets provider.',
    );
    expect(port.write).not.toHaveBeenCalled();
  });

  it('adds no .env.schema to a project that has none', async () => {
    const port = schema('', null);
    expect(await schemaSink(port).keep([{ name: 'TOKEN', value: '' }])).toBe(
      'Set TOKEN in .env or your secrets provider.',
    );
    expect(port.write).not.toHaveBeenCalled();
  });
});

describe('workspaceSink', () => {
  it('picks the keychain in the Scratch Pad and the schema in a project, at each call', async () => {
    let scratchpad = true;
    const sinks: Record<'values' | 'names', SecretSink> = {
      values: { holds: 'values', names: async () => ['K'], keep: async () => 'kept' },
      names: { holds: 'names', names: async () => ['S'], keep: async () => 'declared' },
    };
    const sink = workspaceSink(() => scratchpad, sinks);
    expect([sink.holds, await sink.names(), await sink.keep([])]).toEqual([
      'values',
      ['K'],
      'kept',
    ]);
    scratchpad = false;
    expect([sink.holds, await sink.names(), await sink.keep([])]).toEqual([
      'names',
      ['S'],
      'declared',
    ]);
  });
});
