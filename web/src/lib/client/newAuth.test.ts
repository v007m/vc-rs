import { Code, ConnectError } from '@connectrpc/connect';
import { describe, expect, it, vi } from 'vitest';
import { EditOp } from '#lib/gen/vibranium/engine/v1/engine_pb.ts';
import { NewAuth, authConfigPort, suggestedName, type AuthConfigPort } from './newAuth.svelte.ts';
import type { Secret, SecretHolds, SecretSink } from './secretSink.ts';

const VALUE = 'tok-9f2c-never-written';

function setup(holds: SecretHolds = 'values', stored: string[] = []) {
  const order: string[] = [];
  const sink: SecretSink = {
    holds,
    names: vi.fn(async () => stored),
    keep: vi.fn(async (secrets: readonly Secret[]) => {
      order.push('keep');
      return `Kept ${secrets.map((s) => s.name).join(', ')}.`;
    }),
  };
  const config: AuthConfigPort = {
    read: vi.fn(async () => ({ text: 'project: shop\n', digest: 'd1' })),
    write: vi.fn(async () => {
      order.push('write');
    }),
  };
  const form = new NewAuth({ sink, config }, ['taken']);
  return { form, sink, config, order };
}

/** The value of the first edit the config was written with. */
function firstValue(config: AuthConfigPort): unknown {
  return vi.mocked(config.write).mock.calls[0]?.[0][0]?.value;
}

describe('suggestedName', () => {
  it('joins the ID and the field, once when the ID ends in it', () => {
    expect(suggestedName('shop', 'token')).toBe('SHOP_TOKEN');
    expect(suggestedName('shopToken', 'token')).toBe('SHOP_TOKEN');
    expect(suggestedName('token', 'token')).toBe('TOKEN');
    expect(suggestedName('aws', 'secretAccessKey')).toBe('AWS_SECRET_ACCESS_KEY');
    expect(suggestedName('', 'clientSecret')).toBe('CLIENT_SECRET');
  });
});

describe('NewAuth', () => {
  it('says what is missing until the form can be written', () => {
    const { form } = setup();
    expect(form.problem).toBe('Give the auth a camelCase ID, such as shopToken.');
    form.id = 'Shop';
    expect(form.problem).toBe('Give the auth a camelCase ID, such as shopToken.');
    form.id = 'taken';
    expect(form.problem).toBe('The config has an auth taken already.');
    form.id = 'shop';
    expect(form.problem).toBe('Fill in Token.');
    form.values.token = VALUE;
    expect(form.problem).toBeUndefined();
    form.names.token = '9BAD';
    expect(form.problem).toBe('Use letters, digits and _, not starting with a digit: SHOP_TOKEN.');
  });

  it('refuses two fields naming one secret', () => {
    const { form } = setup();
    form.choose('awsSigV4');
    form.id = 'aws';
    Object.assign(form.values, { region: 'eu-west-1', service: 's3' });
    Object.assign(form.values, { accessKeyId: 'AKIA', secretAccessKey: VALUE });
    form.names.secretAccessKey = 'AWS_ACCESS_KEY_ID';
    expect(form.problem).toBe('Two fields name the secret AWS_ACCESS_KEY_ID.');
  });

  it('keeps the value, then writes only its reference, and forgets it (Scratch Pad)', async () => {
    const { form, sink, config, order } = setup();
    form.id = 'shop';
    form.values.token = VALUE;
    expect(await form.create()).toEqual({
      id: 'shop',
      said: 'Added the auth shop. Kept SHOP_TOKEN.',
    });
    expect(sink.keep).toHaveBeenCalledWith([{ name: 'SHOP_TOKEN', value: VALUE }]);
    const edits = [
      {
        pointer: '/auth',
        op: 'set',
        value: [{ id: 'shop', type: 'bearer', token: '${secret.SHOP_TOKEN}' }],
      },
    ];
    expect(config.write).toHaveBeenCalledWith(edits, 'd1');
    expect(JSON.stringify(vi.mocked(config.write).mock.calls)).not.toContain(VALUE);
    expect(order).toEqual(['keep', 'write']);
    expect(form.values).toEqual({});
  });

  it('writes choices, lists and optional fields as typed, leaving out the empty ones', async () => {
    const { form, config } = setup();
    form.choose('oauth2ClientCredentials');
    form.id = 'shopOauth';
    Object.assign(form.values, {
      tokenUrl: ' https://login.test/token ',
      clientId: 'shop-ui',
      clientSecret: VALUE,
      scopes: 'read, write',
    });
    await form.create();
    expect(firstValue(config)).toEqual([
      {
        id: 'shopOauth',
        type: 'oauth2ClientCredentials',
        tokenUrl: 'https://login.test/token',
        clientId: 'shop-ui',
        clientSecret: '${secret.SHOP_OAUTH_CLIENT_SECRET}',
        scopes: ['read', 'write'],
      },
    ]);
  });

  it('writes the default choice when none is picked', async () => {
    const { form, config } = setup();
    form.choose('apiKey');
    form.id = 'shopKey';
    Object.assign(form.values, { name: 'x-api-key', value: VALUE });
    await form.create();
    expect(firstValue(config)).toEqual([
      {
        id: 'shopKey',
        type: 'apiKey',
        in: 'header',
        name: 'x-api-key',
        value: '${secret.SHOP_KEY_VALUE}',
      },
    ]);
  });

  it('refuses a name the keychain holds, keeping and writing nothing (D1843)', async () => {
    const { form, sink, config } = setup('values', ['SHOP_TOKEN']);
    form.id = 'shop';
    form.values.token = VALUE;
    expect(await form.create()).toBeUndefined();
    expect(form.error).toBe(
      'SHOP_TOKEN is a Scratch Pad secret already: pick another name, or replace its value in Your settings.',
    );
    expect([sink.keep, config.write].map((f) => vi.mocked(f).mock.calls.length)).toEqual([0, 0]);
  });

  it('in a project asks names only and declares them, sending no value', async () => {
    const { form, sink } = setup('names', ['SHOP_TOKEN']);
    form.id = 'shop';
    expect(form.problem).toBeUndefined();
    expect(await form.create()).toEqual({
      id: 'shop',
      said: 'Added the auth shop. Kept SHOP_TOKEN.',
    });
    expect(sink.keep).toHaveBeenCalledWith([{ name: 'SHOP_TOKEN', value: '' }]);
    form.names.token = '';
    expect(form.problem).toBe('Fill in Token.');
  });

  it('after a failed write, says what was kept and tries the write alone again', async () => {
    const { form, sink, config } = setup();
    vi.mocked(config.write).mockRejectedValueOnce(new ConnectError('moved', Code.Aborted));
    form.choose('basic');
    form.id = 'shop';
    form.values.username = 'ops';
    form.values.password = VALUE;
    expect(await form.create()).toBeUndefined();
    expect(form.error).toBe(
      'vibranium.config.yaml changed on disk meanwhile; try again. SHOP_PASSWORD kept; try again to add the auth.',
    );
    expect(form.values).toEqual({ username: 'ops' });
    expect(form.problem).toBeUndefined();
    vi.mocked(sink.names).mockResolvedValueOnce(['SHOP_PASSWORD']);
    expect(await form.create()).toEqual({ id: 'shop', said: 'Added the auth shop.' });
    expect(vi.mocked(sink.keep).mock.calls).toHaveLength(1);
    expect(vi.mocked(config.write).mock.calls[1]?.[0][0]?.value).toEqual([
      { id: 'shop', type: 'basic', username: 'ops', password: '${secret.SHOP_PASSWORD}' },
    ]);
  });

  it('shows the engine’s words for another failure, and a type switch forgets the fields', async () => {
    const { form, sink } = setup();
    vi.mocked(sink.keep).mockRejectedValueOnce(new ConnectError('keychain locked', Code.Internal));
    form.id = 'shop';
    form.values.token = VALUE;
    form.names.token = 'MINE';
    expect(await form.create()).toBeUndefined();
    expect(form.error).toBe('keychain locked');
    form.choose('basic');
    expect([form.kind, form.values, form.names]).toEqual(['basic', {}, {}]);
  });
});

describe('authConfigPort', () => {
  it('reads the config and writes guarded pointer edits', async () => {
    const client = {
      readFile: vi.fn(async () => ({ text: 'a: 1\n', digest: 'd1' })),
      editFile: vi.fn(async () => ({})),
    };
    const port = authConfigPort(client as never);
    expect(await port.read()).toEqual({ text: 'a: 1\n', digest: 'd1' });
    expect(client.readFile).toHaveBeenCalledWith({ path: 'vibranium.config.yaml' });
    await port.write([{ pointer: '/auth', op: 'set', value: [] }], 'd1');
    expect(client.editFile).toHaveBeenCalledWith({
      path: 'vibranium.config.yaml',
      digest: 'd1',
      edits: [{ pointer: '/auth', op: EditOp.SET, valueJson: '[]' }],
      write: true,
    });
  });
});
