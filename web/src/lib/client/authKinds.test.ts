import { describe, expect, it } from 'vitest';
import { AUTH_KINDS, KIND_IDS, authEdits, words } from './authKinds.ts';
import { parseShape } from './configShape.ts';

const CONFIG = `syntaxVersion: 2
project: shop
# auth comes later
http:
  retry: 2
  tls:
    ca: {$file: certs/ca.pem}

    clients:
      - id: partner
auth:
  - id: shopToken
    type: bearer
`;

describe('auth kinds (D1726)', () => {
  it('offers the six types D1726 names, in order, by the config’s spelling', () => {
    expect(KIND_IDS).toEqual([
      'bearer',
      'basic',
      'apiKey',
      'oauth2ClientCredentials',
      'awsSigV4',
      'mtls',
    ]);
    const secrets = KIND_IDS.map((id) =>
      AUTH_KINDS[id].fields.filter((f) => 'secret' in f).map((f) => f.key),
    );
    expect(secrets).toEqual([
      ['token'],
      ['password'],
      ['value'],
      ['clientSecret'],
      ['accessKeyId', 'secretAccessKey', 'sessionToken'],
      ['cert', 'key'],
    ]);
  });

  it('builds a plain auth whole, and a client certificate as an mtls auth and its client', () => {
    const plain = AUTH_KINDS.bearer.build('shop', 'bearer', { token: '${secret.SHOP_TOKEN}' });
    expect(plain).toEqual({ auth: { id: 'shop', type: 'bearer', token: '${secret.SHOP_TOKEN}' } });
    const pem = { cert: '${secret.P_CERT}', key: '${secret.P_KEY}' };
    expect(AUTH_KINDS.mtls.build('partner', 'mtls', pem)).toEqual({
      auth: { id: 'partner', type: 'mtls', clientCert: 'partnerCert' },
      client: { id: 'partnerCert', ...pem },
    });
  });

  it('splits a list field at spaces and commas', () => {
    expect(words(' read, write  admin,')).toEqual(['read', 'write', 'admin']);
    expect(words('')).toEqual([]);
  });
});

describe('authEdits', () => {
  const auth = { id: 'shop', type: 'bearer', token: '${secret.SHOP_TOKEN}' };
  const client = { id: 'shopCert', cert: '${secret.C}', key: '${secret.K}' };
  const plan = (text: string, built: Parameters<typeof authEdits>[0] = { auth, client }) =>
    authEdits(built, parseShape(text) ?? null);

  it('adds an item to lists the config has, past comments and blank lines', () => {
    expect(plan(CONFIG)).toEqual({
      edits: [
        { pointer: '/http/tls/clients/-', op: 'insert', value: client },
        { pointer: '/auth/-', op: 'insert', value: auth },
      ],
    });
  });

  it('adds to a list written quoted, with a space before its colon or as an empty flow list', () => {
    const insert = { edits: [{ pointer: '/auth/-', op: 'insert', value: auth }] };
    expect(plan('"auth":\n  - id: partner\n', { auth })).toEqual(insert);
    expect(plan('auth :\n  - id: partner\n', { auth })).toEqual(insert);
    expect(plan('auth: []\n', { auth })).toEqual(insert);
    expect(plan('{"auth": []}', { auth })).toEqual(insert);
  });

  it('refuses a flow list with items, which the engine cannot add to, never replacing it', () => {
    const says = (list: string) => ({
      problem: `${list} is written as a flow list; write it as a block list to add here.`,
    });
    expect(plan('{"auth": [{"id": "partner"}]}', { auth })).toEqual(says('auth'));
    expect(plan('auth: [{id: partner}]\n', { auth })).toEqual(says('auth'));
    expect(plan('http: {tls: {clients: [{id: partner}]}}\n')).toEqual(says('http.tls.clients'));
  });

  it('refuses to edit through an alias, never replacing what it stands for', () => {
    const lists = 'shared: &list\n  - id: partner\nbase: &d\n  retry: 2\n';
    expect(plan(`${lists}auth: *list\n`, { auth })).toEqual({
      problem: 'auth is an alias; edit it in the editor.',
    });
    expect(plan(`${lists}http: *d\n`)).toEqual({
      problem: 'http is an alias; edit it in the editor.',
    });
    expect(plan('http: &d\n  tls: &t\n    clients:\n      - id: p\nauth: &a\n  - id: q\n')).toEqual(
      {
        edits: [
          { pointer: '/http/tls/clients/-', op: 'insert', value: client },
          { pointer: '/auth/-', op: 'insert', value: auth },
        ],
      },
    );
  });

  it('sets a new list, with the maps above it, where the config has none', () => {
    expect(plan('project: shop\nhttp:\n  retry: 2\n')).toEqual({
      edits: [
        { pointer: '/http/tls/clients', op: 'set', value: [client] },
        { pointer: '/auth', op: 'set', value: [auth] },
      ],
    });
  });

  it('replaces a key that holds nothing, or a map above it that does', () => {
    const empty = (at: string) => [
      { pointer: at, op: 'remove' },
      { pointer: '/auth', op: 'set', value: [auth] },
    ];
    expect(plan('auth:\n', { auth })).toEqual({ edits: empty('/auth') });
    expect(plan('auth: ~\n', { auth })).toEqual({ edits: empty('/auth') });
    expect(plan('http:\n  tls:\n', { auth, client })).toEqual({
      edits: [
        { pointer: '/http/tls', op: 'remove' },
        { pointer: '/http/tls/clients', op: 'set', value: [client] },
        { pointer: '/auth', op: 'set', value: [auth] },
      ],
    });
    expect(plan('auth: []\n', { auth })).toEqual({
      edits: [{ pointer: '/auth/-', op: 'insert', value: auth }],
    });
  });

  it('refuses a key that holds a map or text where a list or map belongs', () => {
    expect(plan('auth: {id: shop}\n', { auth })).toEqual({
      problem: 'auth in the config is not a list.',
    });
    expect(plan('http: plain\n')).toEqual({ problem: 'http is not a map.' });
    expect(plan('- a\n', { auth })).toEqual({ problem: 'The config is not a map.' });
  });

  it('says an empty or comments-only config needs its settings first', () => {
    const empty = {
      problem: 'The config holds nothing yet; write its settings in the editor first.',
    };
    expect(plan('', { auth })).toEqual(empty);
    expect(plan('# shop\n\n# more\n')).toEqual(empty);
  });
});
