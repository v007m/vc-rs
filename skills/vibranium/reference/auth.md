# Auth, secrets and TLS (for agents)

Every block on this page is checked with `vc check` in Vibranium's own test suite. The full reference is at https://v007m.github.io/vc-rs/reference/auth/.

## How auth is wired

- Auths are defined once, in the config's `auth:` list, each with an `id` and a `type`.
- Anything that sends a request names one: `auth: <id>` on an api file (all its apis), an api, a test, a step or an action. The most specific wins. `auth: none` sends none, which is how a test checks for 401.
- Credentials come from `${secret.NAME}`, never literal text. A literal `secretAccessKey` or `sessionToken` is V4014; a literal token or password works but is committed to git with the config, so don't write one.
- Tokens are fetched once per run and shared (the token cache). A `flow` auth's `refreshOn: [401]` (the default) runs the login again and retries once when the server rejects the token.
- `vc explain <test>` shows which auth a request uses and where that came from. When credentials cannot be obtained at run time, the test fails with V5114 and the message says why.

## Secrets

```yaml title="vibranium.config.yaml"
syntaxVersion: 2
project: shop

vars:
  shopUrl: https://shop.local.example
  idpUrl: https://login.local.example
  tvRefreshToken: ""

profiles:
  - id: dev
    default: true

secrets:
  provider: env              # the environment and .env; `varlock` reads 1Password, Vault, AWS and others
  schema: .env.schema

http:
  tls:
    ca: ${secret.INTERNAL_CA}          # extra trusted roots, PEM
    clients:
      - id: partnerCert                 # a client certificate for some hosts
        hosts: [partner.example, '*.partner.example']
        cert: ${secret.PARTNER_CERT}
        key: ${secret.PARTNER_KEY}
      - id: tenantB                     # or a PKCS #12 bundle
        pkcs12: ${secret.TENANT_B_P12}
        passphrase: ${secret.TENANT_B_PASSPHRASE}

auth:
  - id: shopToken
    type: bearer
    token: ${secret.SHOP_TOKEN}

  - id: adminBasic
    type: basic
    username: admin
    password: ${secret.ADMIN_PASSWORD}

  - id: partnerKey
    type: apiKey
    in: header                 # or `query`
    name: x-api-key
    value: ${secret.PARTNER_KEY_VALUE}

  - id: ciClient
    type: oauth2ClientCredentials
    tokenUrl: ${var.idpUrl}/oauth/token
    clientId: ci-runner
    clientSecret: ${secret.CI_CLIENT_SECRET}
    scopes: [orders:read, orders:write]
    audience: https://shop.example

  - id: userLogin
    type: oauth2Password
    tokenUrl: ${var.idpUrl}/oauth/token
    clientId: shop-cli
    username: ada@example.com
    password: ${secret.ADA_PASSWORD}

  - id: browserLogin           # opens the browser once, then caches the token
    type: oauth2AuthorizationCode
    authorizationUrl: ${var.idpUrl}/authorize
    tokenUrl: ${var.idpUrl}/oauth/token
    clientId: shop-cli
    pkce: true
    redirectPort: 8765

  - id: refreshLogin
    type: oauth2RefreshToken
    tokenUrl: ${var.idpUrl}/oauth/token
    clientId: shop-cli
    refreshToken: ${secret.SHOP_REFRESH_TOKEN}

  - id: routerAdmin            # HTTP Digest: answers the server's 401 challenge
    type: digest
    username: admin
    password: ${secret.ADMIN_PASSWORD}
    algorithm: SHA-256         # optional pin

  - id: tvLogin                # device code: shows a code at a terminal, keeps the refresh token
    type: oauth2DeviceCode
    deviceAuthorizationUrl: ${var.idpUrl}/oauth/device/code
    tokenUrl: ${var.idpUrl}/oauth/token
    clientId: tv-app
    scopes: [orders:read, offline_access]
    refreshToken: ${var.tvRefreshToken}   # "" by default; a secret in the CI profile, so CI never prompts

  - id: ordersOnBehalf         # token exchange: trades userLogin's token for one orders accepts
    type: oauth2TokenExchange
    tokenUrl: ${var.idpUrl}/oauth/token
    clientId: ci-runner
    clientSecret: ${secret.CI_CLIENT_SECRET}
    subjectAuth: userLogin     # or subjectToken: ${var.userToken}
    audience: orders-api

  - id: sessionLogin           # any login: requests, saves, then what to send
    type: flow
    refreshBefore: 30s
    refreshOn: [401, 419]
    requests:
      - id: login
        method: POST
        url: ${var.shopUrl}/login
        body:
          username: ada
          password: ${secret.ADA_PASSWORD}
        expect:
          status: 200
        save:
          sessionId: ${response.body.session.id}
          ttl: ${response.body.expiresIn | int}
    apply:
      headers:
        x-session: ${var.sessionId}
      cookies:
        sid: ${var.sessionId}
    expiresIn: ${var.ttl}s

  - id: tenantBCert
    type: mtls
    clientCert: tenantB         # an id from http.tls.clients

  - id: ordersIam
    type: awsSigV4
    region: us-east-1           # lowercase scope names (V2316 otherwise)
    service: execute-api
    accessKeyId: ${secret.AWS_ACCESS_KEY_ID}
    secretAccessKey: ${secret.AWS_SECRET_ACCESS_KEY}
```

```dotenv title=".env.schema"
# Committed. Names only; values go in .env (gitignored) or the CI's secret store.
SHOP_TOKEN=
ADMIN_PASSWORD=
PARTNER_KEY_VALUE=
CI_CLIENT_SECRET=
ADA_PASSWORD=
SHOP_REFRESH_TOKEN=
INTERNAL_CA=
PARTNER_CERT=
PARTNER_KEY=
TENANT_B_P12=
TENANT_B_PASSPHRASE=
AWS_ACCESS_KEY_ID=
AWS_SECRET_ACCESS_KEY=
# @optional
DEBUG_TOKEN=
```

- A name used but not declared in `.env.schema` is V2106. A declared name without a value stops `vc run` and `vc load` before anything is sent (V5114, exit 2), unless it is marked `# @optional`.
- Secret values are masked everywhere `vc` prints or stores them: console, `--json`, reports, history. So are `authorization`, cookie and token headers. Do not undo that by echoing a value yourself.
- The secret file is `.env`. Never read it aloud, `cat` it, or commit it. To check a secret is set without revealing it, run `vc run` on one test that needs it: a missing value stops the run with V5114 naming the secret. `vc check` and `vc plan` do not report missing values.

## Using an auth

```yaml title="services/shop/shop.api.yaml"
name: Shop
baseUrl: ${var.shopUrl}
auth: shopToken             # every api below, unless it says otherwise

apis:
  - id: listOrders
    path: /orders
  - id: getPartnerFeed
    path: /partner/feed
    auth: partnerKey
  - id: health
    path: /health
    auth: none
```

```yaml title="services/shop/auth.test.yaml"
name: Auth rules
tests:
  - id: listsOrdersWithToken
    name: Lists orders with the shop token
    call: shop#listOrders
    expect:
      status: 200

  - id: rejectsMissingToken
    name: Rejects a request without a token
    call: shop#listOrders
    auth: none
    expect:
      status: 401

  - id: forbidsOtherTenant
    name: Forbids a caller from another tenant
    call: shop#listOrders
    auth: tenantBCert
    expect:
      status: 403
```

## A plugin auth

For a scheme none of the types cover, a plugin computes the headers. It is loaded from a path or a package named in `plugins:`:

```yaml title="vibranium.config.yaml (excerpt)"
plugins:
  - id: stamp
    source: path:plugins/stamp
auth:
  - id: stamped
    type: plugin
    plugin: stamp
    config:
      keyId: ci
```

## When auth fails

| Symptom | Look at |
| --- | --- |
| V2106 at check time | Add the name to `.env.schema` |
| V5114 at run time | The secret has no value in this environment, or the token endpoint refused. The message names which |
| 401 on every test | `vc explain <test>` for the auth in effect; `vc call <api>` to see the raw response |
| 401 only after a while | The token expired: on a `flow` check `refreshOn`, `expiresIn` and `refreshBefore` |
| TLS errors (V5105) | `http.tls.ca` for a private CA; a client certificate in `http.tls.clients` with the right `hosts` |
| V5125, V5126, V5127 | A certificate or key cannot be read, its parts do not match, or the server refused it |
