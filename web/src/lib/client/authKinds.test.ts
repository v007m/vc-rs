import { describe, expect, it } from 'vitest';
import { AUTH_KINDS, KIND_IDS, authEdits, hasBlockKey, words } from './authKinds.ts';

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

describe('hasBlockKey', () => {
  it('finds a key under its parents, past comments and blank lines', () => {
    expect(hasBlockKey(CONFIG, ['auth'])).toBe(true);
    expect(hasBlockKey(CONFIG, ['http', 'tls', 'clients'])).toBe(true);
    expect(hasBlockKey(CONFIG, ['http', 'retry'])).toBe(true);
  });

  it('does not find a key outside its parent, at another depth, or by its prefix', () => {
    expect(hasBlockKey(CONFIG, ['http', 'clients'])).toBe(false);
    expect(hasBlockKey(CONFIG, ['tls'])).toBe(false);
    expect(hasBlockKey(CONFIG, ['http', 'tls', 'ca', 'x'])).toBe(false);
    expect(hasBlockKey('authX: 1\n', ['auth'])).toBe(false);
    expect(hasBlockKey('http:\n  retry: 2\nauth: []\n', ['http', 'auth'])).toBe(false);
    expect(hasBlockKey('http: {tls: {clients: []}}\n', ['http', 'tls', 'clients'])).toBe(false);
    expect(hasBlockKey('', ['auth'])).toBe(false);
  });

  it('reads CRLF line ends', () => {
    expect(hasBlockKey('http:\r\n  tls:\r\n    clients: []\r\n', ['http', 'tls', 'clients'])).toBe(
      true,
    );
  });
});

describe('authEdits', () => {
  const auth = { id: 'shop', type: 'bearer', token: '${secret.SHOP_TOKEN}' };
  const client = { id: 'shop', cert: '${secret.C}', key: '${secret.K}' };

  it('adds an item to lists the config has', () => {
    expect(authEdits({ auth, client }, CONFIG)).toEqual([
      { pointer: '/http/tls/clients/-', op: 'insert', value: client },
      { pointer: '/auth/-', op: 'insert', value: auth },
    ]);
  });

  it('sets a new list, with the maps above it, where the config has none', () => {
    expect(authEdits({ auth, client }, 'project: shop\n')).toEqual([
      { pointer: '/http/tls/clients', op: 'set', value: [client] },
      { pointer: '/auth', op: 'set', value: [auth] },
    ]);
    expect(authEdits({ auth }, 'project: shop\n')).toEqual([
      { pointer: '/auth', op: 'set', value: [auth] },
    ]);
  });
});
