import { Code, ConnectError } from '@connectrpc/connect';
import { describe, expect, it, vi } from 'vitest';
import { EditOp } from '#lib/gen/vibranium/engine/v1/engine_pb.ts';
import { NewAuth, authConfigPort, suggestedName, type AuthConfigPort } from './newAuth.svelte.ts';
import { keychainSink, type Secret, type SecretHolds, type SecretSink } from './secretSink.ts';

const VALUE = 'tok-9f2c-never-written';

const CONFIG = 'project: shop\nprofiles:\n  - id: taken\n';

/** The config as the port reads it. */
const yaml = (text: string, digest = 'd2') => ({ path: 'vibranium.config.yaml', text, digest });

async function setup(holds: SecretHolds = 'values', stored: string[] = [], text = CONFIG) {
  const order: string[] = [];
  const sink: SecretSink = {
    holds,
    names: vi.fn(async () => stored),
    keep: vi.fn(async (secrets: readonly Secret[], kept?: (name: string) => void) => {
      order.push('keep');
      secrets.forEach(({ name }) => kept?.(name));
      return `Kept ${secrets.map((s) => s.name).join(', ')}.`;
    }),
    release: vi.fn(async () => {}),
  };
  const config: AuthConfigPort = {
    read: vi.fn(async () => yaml(text, 'd1')),
    preview: vi.fn(async () => {
      order.push('preview');
    }),
    write: vi.fn(async () => {
      order.push('write');
    }),
  };
  const form = new NewAuth({ sink, config });
  await form.open();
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
  it('says what is missing until the form can be written', async () => {
    const { form } = await setup();
    expect(form.problem).toBe('Give the auth a camelCase ID, such as shopToken.');
    form.id = 'Shop';
    expect(form.problem).toBe('Give the auth a camelCase ID, such as shopToken.');
    form.id = 'taken';
    expect(form.problem).toBe('Fill in Token.');
    form.values.token = VALUE;
    expect(form.problem).toBe('The config has an ID taken already.');
    form.id = 'shop';
    expect(form.problem).toBeUndefined();
    form.names.token = '9BAD';
    expect(form.problem).toBe('Use letters, digits and _, not starting with a digit: SHOP_TOKEN.');
  });

  it('refuses the ID none, which means no auth', async () => {
    const { form } = await setup();
    form.id = 'none';
    form.values.token = VALUE;
    expect(form.problem).toBe('`none` means no auth where an auth is named; pick another ID.');
    expect(await form.create()).toBeUndefined();
  });

  it('asks a value for a name declared with none stored, and stores the one typed (D1859)', async () => {
    const { config } = await setup();
    const port = {
      list: vi.fn(async () => ({ entries: [{ name: 'SHOP_TOKEN', stored: false }], lifetime: '' })),
      set: vi.fn(async () => {}),
      remove: vi.fn(async () => ({ removed: [], kept: [] })),
    };
    const form = new NewAuth({ sink: keychainSink(port), config });
    await form.open();
    form.id = 'shop';
    expect([form.isStored('token'), form.problem]).toEqual([false, 'Fill in Token.']);
    form.values.token = VALUE;
    expect(form.problem).toBeUndefined();
    expect(await form.create()).toBeDefined();
    expect(port.set).toHaveBeenCalledWith('SHOP_TOKEN', VALUE);
  });

  it('refuses two fields naming one secret', async () => {
    const { form } = await setup();
    form.choose('awsSigV4');
    form.id = 'aws';
    Object.assign(form.values, { region: 'eu-west-1', service: 's3' });
    Object.assign(form.values, { accessKeyId: 'AKIA', secretAccessKey: VALUE });
    form.names.secretAccessKey = 'AWS_ACCESS_KEY_ID';
    expect(form.problem).toBe('Two fields name the secret AWS_ACCESS_KEY_ID.');
  });

  it('keeps the value, then writes only its reference, and forgets it (Scratch Pad)', async () => {
    const { form, sink, config, order } = await setup();
    form.id = 'shop';
    form.values.token = VALUE;
    expect(await form.create()).toEqual({
      id: 'shop',
      said: 'Added the auth shop. Kept SHOP_TOKEN.',
    });
    expect(sink.keep).toHaveBeenCalledWith(
      [{ name: 'SHOP_TOKEN', value: VALUE }],
      expect.any(Function),
    );
    const edits = [
      {
        pointer: '/auth',
        op: 'set',
        value: [{ id: 'shop', type: 'bearer', token: '${secret.SHOP_TOKEN}' }],
      },
    ];
    expect(config.write).toHaveBeenCalledWith(edits, 'd1');
    expect(JSON.stringify(vi.mocked(config.write).mock.calls)).not.toContain(VALUE);
    expect(order).toEqual(['preview', 'keep', 'write']);
    expect(config.preview).toHaveBeenCalledWith(edits, 'd1', ['SHOP_TOKEN']);
    expect(JSON.stringify(vi.mocked(config.preview).mock.calls)).not.toContain(VALUE);
    expect(form.values).toEqual({});
  });

  it('works on the form as it was when Add was pressed, whatever is cleared meanwhile', async () => {
    const { form, sink, config } = await setup();
    form.id = 'shop';
    form.values.token = VALUE;
    vi.mocked(sink.names).mockImplementationOnce(async () => {
      form.clear();
      form.id = 'other';
      form.names.token = 'OTHER_TOKEN';
      return [];
    });
    expect(await form.create()).toEqual({
      id: 'shop',
      said: 'Added the auth shop. Kept SHOP_TOKEN.',
    });
    expect(sink.keep).toHaveBeenCalledWith(
      [{ name: 'SHOP_TOKEN', value: VALUE }],
      expect.any(Function),
    );
    expect(firstValue(config)).toEqual([
      { id: 'shop', type: 'bearer', token: '${secret.SHOP_TOKEN}' },
    ]);
  });

  it('writes choices, lists and optional fields as typed, leaving out the empty ones', async () => {
    const { form, config } = await setup();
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
    const { form, config } = await setup();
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
    const { form, sink, config } = await setup('values', ['SHOP_TOKEN']);
    form.id = 'shop';
    form.values.token = VALUE;
    expect(await form.create()).toBeUndefined();
    expect(form.error).toBe(
      'SHOP_TOKEN is a Scratch Pad secret already: pick another name, or replace its value in Your settings.',
    );
    expect([sink.keep, config.write].map((f) => vi.mocked(f).mock.calls.length)).toEqual([0, 0]);
  });

  it('in a project asks names only and declares them, sending no value', async () => {
    const { form, sink } = await setup('names', ['SHOP_TOKEN']);
    form.id = 'shop';
    expect(form.problem).toBeUndefined();
    expect(await form.create()).toEqual({
      id: 'shop',
      said: 'Added the auth shop. Kept SHOP_TOKEN.',
    });
    expect(sink.keep).toHaveBeenCalledWith(
      [{ name: 'SHOP_TOKEN', value: '' }],
      expect.any(Function),
    );
    form.names.token = '';
    expect(form.problem).toBe('Fill in Token.');
  });

  it('after a failed write, says what was stored and uses it when trying again (D1856)', async () => {
    const { form, sink, config } = await setup();
    vi.mocked(config.write).mockRejectedValueOnce(new ConnectError('moved', Code.Aborted));
    form.choose('basic');
    form.id = 'shop';
    form.values.username = 'ops';
    form.values.password = VALUE;
    expect(await form.create()).toBeUndefined();
    expect(form.error).toBe(
      'vibranium.config.yaml changed on disk meanwhile; try again. SHOP_PASSWORD is stored; leave its value empty to use it when you try again.',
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
    const { form, sink } = await setup();
    vi.mocked(sink.keep).mockRejectedValueOnce(new ConnectError('keychain locked', Code.Internal));
    form.id = 'shop';
    form.values.token = VALUE;
    form.names.token = 'MINE';
    expect(await form.create()).toBeUndefined();
    expect(form.error).toBe('keychain locked');
    form.choose('basic');
    expect([form.kind, form.values, form.names]).toEqual(['basic', {}, {}]);
  });

  it('after a keychain failure part way, names what was stored and uses it on the next try', async () => {
    const { form, sink, config } = await setup();
    vi.mocked(sink.keep).mockImplementationOnce(async (_secrets, kept) => {
      kept?.('AWS_ACCESS_KEY_ID');
      throw new ConnectError('keychain locked', Code.Internal);
    });
    form.choose('awsSigV4');
    form.id = 'aws';
    Object.assign(form.values, { region: 'eu-west-1', service: 's3' });
    Object.assign(form.values, { accessKeyId: 'AKIA-1', secretAccessKey: VALUE });
    expect(await form.create()).toBeUndefined();
    expect(form.error).toBe(
      'keychain locked AWS_ACCESS_KEY_ID is stored; leave its value empty to use it when you try again.',
    );
    expect(form.values).toEqual({ region: 'eu-west-1', service: 's3', secretAccessKey: VALUE });
    vi.mocked(sink.names).mockResolvedValueOnce(['AWS_ACCESS_KEY_ID']);
    expect(await form.create()).toBeDefined();
    expect(vi.mocked(config.write).mock.calls).toHaveLength(1);
  });

  it('in a project writes an optional secret only once it is given a name (D1846)', async () => {
    const { form, sink, config } = await setup('names');
    form.choose('awsSigV4');
    form.id = 'aws';
    Object.assign(form.values, { region: 'eu-west-1', service: 's3' });
    expect(form.nameOf('sessionToken')).toBe('');
    expect(form.suggestion('sessionToken')).toBe('AWS_SESSION_TOKEN');
    await form.create();
    const names = vi.mocked(sink.keep).mock.calls[0]?.[0].map(({ name }) => name);
    expect(names).toEqual(['AWS_ACCESS_KEY_ID', 'AWS_SECRET_ACCESS_KEY']);
    expect(firstValue(config)).toEqual([
      {
        id: 'aws',
        type: 'awsSigV4',
        region: 'eu-west-1',
        service: 's3',
        accessKeyId: '${secret.AWS_ACCESS_KEY_ID}',
        secretAccessKey: '${secret.AWS_SECRET_ACCESS_KEY}',
      },
    ]);
    form.names.sessionToken = 'AWS_SESSION_TOKEN';
    expect(form.nameOf('sessionToken')).toBe('AWS_SESSION_TOKEN');
  });

  it('refuses a SigV4 region or service that vc check would (V2316), unless it is a template', async () => {
    const { form } = await setup('names');
    form.choose('awsSigV4');
    form.id = 'aws';
    Object.assign(form.values, { region: 'EU-West-1', service: 's3' });
    expect(form.problem).toBe('Region takes lowercase letters, digits and -.');
    form.values.region = '${var.region}';
    expect(form.problem).toBeUndefined();
  });

  it('waits for the config before Add, and checks every ID it holds (V2001)', async () => {
    const text = 'profiles:\n  - id: dev\nhttp:\n  tls:\n    clients:\n      - id: partnerCert\n';
    const { form, sink, config } = await setup('values', [], text);
    const fresh = new NewAuth({ sink, config });
    expect(fresh.problem).toBe('Reading the config…');
    form.id = 'dev';
    form.values.token = VALUE;
    expect(form.problem).toBe('The config has an ID dev already.');
    form.choose('mtls');
    form.id = 'partner';
    Object.assign(form.values, { cert: 'C', key: VALUE });
    expect(form.problem).toBe('The config has an ID partnerCert already.');
  });

  it('checks the config as it is when adding: a clash or a misfit keeps nothing', async () => {
    const { form, sink, config } = await setup();
    form.id = 'shop';
    form.values.token = VALUE;
    vi.mocked(config.read).mockResolvedValueOnce(yaml('auth:\n  - id: shop\n'));
    expect(await form.create()).toBeUndefined();
    expect(form.error).toBe('The config has an ID shop already.');
    form.id = 'other';
    vi.mocked(config.read).mockResolvedValueOnce(yaml('auth: {a: 1}\n'));
    expect(await form.create()).toBeUndefined();
    expect(form.error).toBe('auth in the config is not a list.');
    vi.mocked(config.read).mockResolvedValueOnce(yaml('auth: [\n'));
    expect(await form.create()).toBeUndefined();
    expect(form.error).toBe('vibranium.config.yaml does not parse; fix it in the editor first.');
    vi.mocked(config.preview).mockRejectedValueOnce(
      new ConnectError('edit 1 adds list items only at the end', Code.InvalidArgument),
    );
    expect(await form.create()).toBeUndefined();
    expect(form.error).toBe('edit 1 adds list items only at the end');
    expect([sink.keep, config.write].map((f) => vi.mocked(f).mock.calls.length)).toEqual([0, 0]);
  });

  it('uses a stored secret left empty, writing its reference and keeping nothing (D1856)', async () => {
    const { form, sink, config } = await setup('values', ['SHOP_TOKEN']);
    form.id = 'shop';
    expect([form.isStored('token'), form.problem]).toEqual([true, undefined]);
    expect(await form.create()).toEqual({ id: 'shop', said: 'Added the auth shop.' });
    expect(sink.keep).not.toHaveBeenCalled();
    expect(vi.mocked(config.preview).mock.calls[0]?.[2]).toEqual([]);
    expect(firstValue(config)).toEqual([
      { id: 'shop', type: 'bearer', token: '${secret.SHOP_TOKEN}' },
    ]);
    form.id = 'other';
    expect(form.isStored('token')).toBe(false);
  });

  it('asks again for a stored secret that was removed meanwhile', async () => {
    const { form, sink, config } = await setup('values', ['SHOP_TOKEN']);
    form.id = 'shop';
    vi.mocked(sink.names).mockResolvedValueOnce([]);
    expect(await form.create()).toBeUndefined();
    expect([form.error, form.problem]).toEqual(['Fill in Token.', 'Fill in Token.']);
    expect([sink.keep, config.write].map((f) => vi.mocked(f).mock.calls.length)).toEqual([0, 0]);
  });

  it('in a project takes back out of .env.schema the names a failed add declared (D1857)', async () => {
    const { form, sink, config } = await setup('names');
    vi.mocked(config.write).mockRejectedValueOnce(new ConnectError('moved', Code.Aborted));
    form.id = 'shop';
    expect(await form.create()).toBeUndefined();
    expect(sink.release).toHaveBeenCalledWith(['SHOP_TOKEN']);
    expect(form.error).toBe('vibranium.config.yaml changed on disk meanwhile; try again.');
    vi.mocked(config.write).mockRejectedValueOnce(new ConnectError('moved', Code.Aborted));
    vi.mocked(sink.release).mockRejectedValueOnce(new ConnectError('stale', Code.Aborted));
    expect(await form.create()).toBeUndefined();
    expect(form.error).toBe(
      'vibranium.config.yaml changed on disk meanwhile; try again. SHOP_TOKEN stays declared in .env.schema with no value, which stops every run (V5114): remove it in Settings › Secrets.',
    );
  });

  it('refuses when the config read at Add is JSON, though the one read at open was not', async () => {
    const { form, sink, config } = await setup();
    form.id = 'shop';
    form.values.token = VALUE;
    vi.mocked(config.read).mockResolvedValueOnce({
      path: 'vibranium.config.json',
      text: '{}',
      digest: 'd1',
    });
    expect(await form.create()).toBeUndefined();
    expect(form.error).toBe(
      'This project’s config is vibranium.config.json; New auth… adds to vibranium.config.yaml only, so add the auth in the editor.',
    );
    expect(
      [sink.keep, config.preview, config.write].map((f) => vi.mocked(f).mock.calls.length),
    ).toEqual([0, 0, 0]);
  });

  it('says a JSON config takes no New auth…, keeping Add off', async () => {
    const { sink, config } = await setup();
    vi.mocked(config.read).mockResolvedValueOnce({
      path: 'vibranium.config.json',
      text: '{}',
      digest: 'd1',
    });
    const form = new NewAuth({ sink, config });
    await form.open();
    form.id = 'shop';
    form.values.token = VALUE;
    expect([form.loaded, form.problem]).toEqual([
      false,
      'This project’s config is vibranium.config.json; New auth… adds to vibranium.config.yaml only, so add the auth in the editor.',
    ]);
    expect(await form.create()).toBeUndefined();
    expect(sink.keep).not.toHaveBeenCalled();
  });

  it('says why the config could not be read, and keeps Add off', async () => {
    const { sink, config } = await setup();
    vi.mocked(config.read).mockRejectedValueOnce(new ConnectError('gone', Code.NotFound));
    const form = new NewAuth({ sink, config });
    await form.open();
    expect([form.error, form.loaded, form.problem]).toEqual(['gone', false, 'Reading the config…']);
  });
});

describe('authConfigPort', () => {
  it('reads the config and writes guarded pointer edits', async () => {
    const client = {
      readFile: vi.fn(async () => ({ text: 'a: 1\n', digest: 'd1' })),
      editFile: vi.fn(async () => ({})),
    };
    const port = authConfigPort(client as never);
    expect(await port.read()).toEqual(yaml('a: 1\n', 'd1'));
    expect(client.readFile).toHaveBeenCalledWith({ path: 'vibranium.config.yaml' });
    await port.preview([{ pointer: '/auth', op: 'set', value: [] }], 'd1', ['SHOP_TOKEN']);
    expect(client.editFile).toHaveBeenLastCalledWith({
      path: 'vibranium.config.yaml',
      digest: 'd1',
      edits: [{ pointer: '/auth', op: EditOp.SET, valueJson: '[]' }],
      declaring: ['SHOP_TOKEN'],
      write: false,
    });
    await port.write([{ pointer: '/auth', op: 'set', value: [] }], 'd1');
    expect(client.editFile).toHaveBeenLastCalledWith({
      path: 'vibranium.config.yaml',
      digest: 'd1',
      edits: [{ pointer: '/auth', op: EditOp.SET, valueJson: '[]' }],
      write: true,
    });
  });
});

describe('authConfigPort read', () => {
  it('reads vibranium.config.json when the project has no YAML config, and fails otherwise', async () => {
    const readFile = vi.fn(async ({ path }: { path: string }) => {
      if (path === 'vibranium.config.yaml') throw new ConnectError('none', Code.NotFound);
      return { text: '{}', digest: 'd9' };
    });
    const port = authConfigPort({ readFile, editFile: vi.fn() } as never);
    expect(await port.read()).toEqual({ path: 'vibranium.config.json', text: '{}', digest: 'd9' });
    readFile.mockRejectedValueOnce(new ConnectError('denied', Code.PermissionDenied));
    await expect(port.read()).rejects.toThrow('denied');
    expect(readFile).toHaveBeenCalledTimes(3);
  });
});
