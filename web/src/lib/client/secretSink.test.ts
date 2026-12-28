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
  sinkFor,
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

/** A schema port that keeps what is written, as the engine would. */
function stored(text: string) {
  const file = { text, digest: 'd1' };
  const port: SchemaPort = {
    read: vi.fn(async () => ({ ...file })),
    write: vi.fn(async (next: string, digest: string) => {
      if (digest !== file.digest) throw new Error('stale');
      Object.assign(file, { text: next, digest: `${digest}+` });
      return { digest: file.digest, problems: 0 };
    }),
  };
  return { port, file };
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
  it('names only the secrets whose value is stored, not one declared without (D1859)', async () => {
    const port = keychain(['OLD', 'GONE']);
    vi.mocked(port.list).mockResolvedValueOnce({
      entries: [
        { name: 'OLD', stored: true },
        { name: 'GONE', stored: false },
      ],
      lifetime: '',
    });
    expect(await keychainSink(port).names()).toEqual(['OLD']);
  });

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

  it('tells each name as it is stored, so a failure part way says which were', async () => {
    const port = keychain();
    vi.mocked(port.set).mockResolvedValueOnce().mockRejectedValueOnce(new Error('locked'));
    const kept: string[] = [];
    const keeping = keychainSink(port).keep(
      [
        { name: 'A', value: 'v-1' },
        { name: 'B', value: 'v-2' },
      ],
      (name) => kept.push(name),
    );
    await expect(keeping).rejects.toThrow('locked');
    expect(kept).toEqual(['A']);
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
    const kept: string[] = [];
    await sink.keep([{ name: 'X', value: '' }], (name) => kept.push(name));
    expect(kept).toEqual(['X']);
    expect(said).toBe(
      'Declared NEW in .env.schema. Set OLD, NEW in .env or your secrets provider.',
    );
  });

  it('tells as kept only the names it declared, never one declared already', async () => {
    const port = schema('OLD=\n');
    const kept: string[] = [];
    const keeping = [
      { name: 'OLD', value: '' },
      { name: 'NEW', value: '' },
    ];
    await schemaSink(port).keep(keeping, (name) => kept.push(name));
    expect(kept).toEqual(['NEW']);
  });

  it('writes nothing when every name is declared already, and tells none as kept', async () => {
    const port = schema('OLD=\n');
    const kept: string[] = [];
    expect(
      await schemaSink(port).keep([{ name: 'OLD', value: '' }], (name) => kept.push(name)),
    ).toBe('Set OLD in .env or your secrets provider.');
    expect(port.write).not.toHaveBeenCalled();
    expect(kept).toEqual([]);
  });

  it('adds no .env.schema to a project that has none, and tells none as kept', async () => {
    const port = schema('', null);
    const kept: string[] = [];
    expect(
      await schemaSink(port).keep([{ name: 'TOKEN', value: '' }], (name) => kept.push(name)),
    ).toBe('Set TOKEN in .env or your secrets provider.');
    expect(port.write).not.toHaveBeenCalled();
    expect(kept).toEqual([]);
  });
});

describe('release', () => {
  it('takes back in a project the names a keep declared, leaving the schema as it was', async () => {
    const before = '# shop\nOLD=\n# the partner\nPARTNER=\n';
    const { port, file } = stored(before);
    const sink = schemaSink(port);
    const kept: string[] = [];
    await sink.keep(
      [
        { name: 'OLD', value: '' },
        { name: 'NEW', value: '' },
      ],
      (name) => kept.push(name),
    );
    expect(file.text).toBe(`${before}NEW=\n`);
    await sink.release(kept);
    expect(file.text).toBe(before);
  });

  it('takes nothing back once the schema changed after the keep, and says so (D1864)', async () => {
    const { port, file } = stored('OLD=\n');
    const sink = schemaSink(port);
    await sink.keep([{ name: 'NEW', value: '' }]);
    const edited = `${file.text}NEW=\n`;
    Object.assign(file, { text: edited, digest: 'by-hand' });
    await expect(sink.release(['NEW'])).rejects.toThrow(
      'NEW stays declared in .env.schema; remove it in Settings › Secrets if nothing uses it.',
    );
    expect(file.text).toBe(edited);
    expect(port.write).toHaveBeenCalledTimes(1);
  });

  it('takes back nothing it did not declare, writing nothing', async () => {
    const { port, file } = stored('NEW=\n');
    await expect(schemaSink(port).release(['NEW'])).rejects.toThrow('NEW stays declared');
    expect(file.text).toBe('NEW=\n');
    expect(port.write).not.toHaveBeenCalled();
  });

  it('keeps a stored value in the Scratch Pad, to be used again', async () => {
    const port = keychain(['A']);
    await keychainSink(port).release(['A']);
    expect(port.remove).not.toHaveBeenCalled();
  });
});

describe('sinkFor', () => {
  const sinks: Record<'values' | 'names', SecretSink> = {
    values: {
      holds: 'values',
      names: async () => [],
      keep: async () => '',
      release: async () => {},
    },
    names: { holds: 'names', names: async () => [], keep: async () => '', release: async () => {} },
  };

  it('picks the keychain in the Scratch Pad and the schema in a project', () => {
    expect(sinkFor({ name: '', scratchpad: true }, sinks)).toBe(sinks.values);
    expect(sinkFor({ name: 'shop', scratchpad: false }, sinks)).toBe(sinks.names);
  });

  it('offers none while the workspace is not known yet, or failed to load (D1847)', () => {
    expect(sinkFor({ name: undefined, scratchpad: false }, sinks)).toBeUndefined();
    expect(sinkFor({ name: '', scratchpad: false }, sinks)).toBeUndefined();
  });
});
