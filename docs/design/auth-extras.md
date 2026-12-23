# HTTP Digest, OAuth2 device code and OAuth2 token exchange (#108)

Status: approved by Sarath on 22 December 2026 (Round 162, D1530–D1551; refinements D1552–D1554), with every recommendation: `md-5` 0.11 is added (Q1), the RFC 2069 legacy answer is given only when the server offers no `qop` (Q2), token exchange may name no client (Q3, extends D802), and a literal `password` is masked in every excerpt (Q4). The PR split is at the end; each PR's status is noted there.

## Goal and scope

Three more entries in the `AuthTypes` registry, so a test can call an api behind HTTP Digest, sign in a device the way a TV or CLI does, or swap one token for another on a user's behalf, with no hook.

- `digest` answers RFC 7616 challenges (MD5, MD5-sess, SHA-256, SHA-256-sess, SHA-512-256, SHA-512-256-sess; `qop` `auth` and `auth-int`), and the RFC 2069 legacy form when the server offers no `qop`.
- `oauth2DeviceCode` runs the RFC 8628 device authorization grant for a person at a terminal, and in CI uses a refresh token from the profile instead.
- `oauth2TokenExchange` posts an RFC 8693 token exchange, its subject (and actor) token from a var or from another auth definition.

Out of scope (D1551): `Proxy-Authenticate`/407, checking `rspauth`, `username*` for non-ASCII names without `userhash`, HA1 as a setting, showing the device code in the TUI or web UI, an opt-in device sign-in in CI, several `audience` values, and `vc auth login <id>`.

## Syntax by example

```yaml
# vibranium.config.yaml
auth:
  - id: legacyAdmin                      # RFC 7616
    type: digest
    username: ${var.adminUser}
    password: ${secret.ADMIN_PASSWORD}
    algorithm: SHA-256                   # optional pin: MD5, MD5-sess, SHA-256, SHA-256-sess, SHA-512-256, SHA-512-256-sess
    qop: auth                            # optional pin: auth | auth-int

  - id: tvLogin                          # RFC 8628
    type: oauth2DeviceCode
    deviceAuthorizationUrl: ${var.idUrl}/oauth/device/code
    tokenUrl: ${var.idUrl}/oauth/token
    clientId: ${var.tvClientId}
    scopes: [orders.read, offline_access]
    audience: https://api.shop.example
    refreshToken: ${var.tvRefreshToken}  # optional; "" in dev, a secret in the CI profile

  - id: partnerLogin
    type: oauth2Password
    tokenUrl: ${var.idUrl}/oauth/token
    clientId: ${var.partnerClientId}
    username: ${var.username}
    password: ${secret.PARTNER_PASSWORD}

  - id: gatewayService
    type: oauth2ClientCredentials
    tokenUrl: ${var.idUrl}/oauth/token
    clientId: ${var.gatewayClientId}
    clientSecret: ${secret.GATEWAY_SECRET}

  - id: ordersOnBehalf                   # RFC 8693
    type: oauth2TokenExchange
    tokenUrl: ${var.idUrl}/oauth/token
    clientId: ${var.gatewayClientId}
    clientSecret: ${secret.GATEWAY_SECRET}
    subjectAuth: { use: partnerLogin, vars: { username: grace } }   # or subjectToken: ${var.userToken}
    subjectTokenType: accessToken        # accessToken (default), refreshToken, idToken, jwt, saml1, saml2, or a URI
    actorAuth: gatewayService            # optional; or actorToken; actorTokenType
    requestedTokenType: accessToken
    resource: [https://orders.internal.example]
    audience: orders-api
```

The names reuse the keys that exist (`username`, `password`, `tokenUrl`, `clientId`, `clientSecret`, `clientAssertion`, `scopes`, `audience`, `refreshToken`, `clientCert`, `refreshBefore`, `refreshOn`). New keys are the RFC parameter names in camelCase (`subject_token` → `subjectToken`); Digest's `algorithm` and `qop` keep the RFC's names, and `algorithm` is a different key from a JWT's `alg`. `deviceAuthorizationUrl` follows `authorizationUrl` and OIDC's `device_authorization_endpoint`. `subjectAuth` and `actorAuth` take the `id | {use, vars}` form of `auth:`.

## HTTP Digest (RFC 7616)

**Handshake.**
1. The first request to an origin goes without `authorization`.
2. A 401 whose `WWW-Authenticate` holds a Digest challenge the definition can answer is stored, and the request is sent again at once.
3. The answer is `authorization: Digest username, realm, nonce, uri, response, algorithm, cnonce, nc, qop, opaque[, userhash]`, per RFC 7616 §3.4: HA1 = H(user:realm:pass), for `-sess` H(HA1:nonce:cnonce); HA2 = H(method:uri), for `auth-int` H(method:uri:H(body)); `response` = H(HA1:nonce:nc:cnonce:qop:HA2).
4. `uri` is the request-target as sent: the path and query, `/` when empty.
5. `cnonce` is 16 bytes from the fresh `AuthPorts.random`, never the run's seed (as D795).
6. With `userhash=true`, the username is sent as H(user:realm).
7. The challenge chosen is the first, in the server's order, whose algorithm is supported and matches a pinned `algorithm`. Its qop is `auth` when offered (or the pinned one), else `auth-int`.
8. A challenge with no `qop` at all is the RFC 2069 legacy form, answered without `cnonce` and `nc` (response = H(HA1:nonce:HA2)). It is never chosen when another challenge offers a qop (D1535).
9. A 401 whose challenges nothing can answer fails the call with V5114 (`AuthError::Challenge`): the test never silently gets the 401. Only that call fails: the refusal is kept on the call's lease, never in the nonce cache, so the next call to the origin goes out unanswered and can get a challenge it answers (D1555).

**Where it sits.** Digest is a signer (`signs` is true): the answer depends on the method, the URL and, for `auth-int`, the body as sent, so it is written in the sign stage, after the hooks and the per-host limit (D443), as SigV4 is. The 401 round trip happens inside retry: `ChallengeRetry` wraps `RefreshOn` whenever the call's auth signs. It reads only 401 responses with `WWW-Authenticate`, gets the call's signer from the lease's held slot (a synchronous `OnceCell::get`) and asks it `challenge(&headers)`.
- If the signer reads a challenge, the policy stores it and retries at once, once per call, and once more when the challenge says `stale=true`. A challenge the signer refuses is put on the call's `Lease` instead (`Lease::refuse`), and the sign stage fails that retry with it before sending.
- Any other 401 is the final response and is **not** passed on to `RefreshOn`, so `expect.status: 401` negative tests work and a wrong password costs exactly two requests.
- SigV4's signer reads no challenge, so it passes straight through.
- The handshake's retries are taken off what the inner `http.retry` policy is told, so they do not use up its `max`; `Delivery.attempts` still counts them.
- Retry runs for any method, as `RefreshOn` does: a Digest server refuses before it processes the request, and the rendered body is `Bytes`, so it can be sent again. Stream opens work unchanged through `OpenStream`.

**Nonce cache.** `TokenCache` (`token_cache.rs`, so it stays within D113's file list) holds a second map `(AuthKey, origin) → Nonce { challenge, used: AtomicU32 }`, with `remember` and `nonce_use`, which counts up. It holds only challenges that can be answered. The origin is the scheme and `wire_host` of the URL as sent, so a hook that rewrites the URL keys the same way as the sign stage. Later requests to that origin answer up front with the next `nc` (8 hex digits); concurrent requests and `vc load` virtual users get distinct counts. A `stale=true` challenge, or `Authentication-Info: nextnonce` on any response, replaces the nonce and restarts `nc` at 1. It lives in memory for the run only. A strict server may refuse `nc` values that arrive out of order under HTTP/2; it answers `stale`, which costs one more round trip.

**Credentials.** Digest's credentials are a `Signer` over the rendered username and password, hiding the password, and never go stale: `digest` joins `NEVER_STALE`, so `refreshBefore` or `refreshOn` on it is V2213 (D938).

**Port (amends D434).**

```rust
pub struct Signing { pub now_ms: u64, pub nonce: Option<NonceUse> }   // non_exhaustive
pub struct NonceUse { pub challenge: Arc<Challenge>, pub count: u32 }
pub trait RequestSigner: Send + Sync {
    fn sign(&self, request: RenderedRequest, at: &Signing) -> Result<RenderedRequest, AuthError>;
    /// The challenge this signer answers in a refused response's headers; none by default.
    fn challenge(&self, headers: &HeaderMap) -> Option<Challenge> { None }
}
```

SigV4 reads only `at.now_ms`. `SignStage` asks `tokens.nonce_use(lease.key, origin)` before it signs, unless the call's lease holds a refusal, which fails the request before it is sent; with no stored challenge Digest sends the request unchanged. `Challenge` holds the parsed fields (realm, nonce, opaque, the chosen algorithm and qop, stale, userhash) opaquely for the executor. `sign` stays synchronous; Digest's draws its cnonce from `Random`, so it is no longer strictly pure.

**Crypto.** MD5 from `md-5` 0.11 (RustCrypto, MIT OR Apache-2.0, on the `digest` 0.11 already in the lock); SHA-256 and SHA-512/256 from `sha2` 0.11. HA1, the session key and the hash states are `Zeroizing`. The module is `crates/adapters/auth/src/digest/` (`challenge.rs`, RFC 7235 auth-param parsing; `answer.rs`; `provider.rs`), registered in `standard` only, as it needs `Random`.

## OAuth2 device code (RFC 8628)

**Order inside the provider.**
1. If `refreshToken` renders non-empty, run only the refresh grant: never prompt, and write nothing to the keychain. An empty value means none, as with `sessionToken`. Since an unset `${secret.X}` fails at render time (D302), the docs show the profile-var pattern: `vars: {tvRefreshToken: ""}` by default, and the `ci` profile sets `${secret.TV_REFRESH_TOKEN}`.
2. Otherwise, the keychain's refresh token (`vibranium`, `<auth>@<clientId>`), shared with `oauth2AuthorizationCode` in `kept.rs`; a refused refresh is forgotten.
3. Otherwise, the device sign-in, where the host can show a code.
4. Otherwise V5114, `AuthError::Device{NoTerminal}`: "a device sign-in needs a person at a terminal: run once with `vc call` in a terminal to keep a refresh token in the keychain, or set `refreshToken` from a secret in your CI profile".

**The sign-in.** POST to `deviceAuthorizationUrl` with `client_id`, `scope` and `audience`; the client authenticates through `ClientAuth`, as RFC 8628 §3.1 requires. Read `device_code`, `user_code`, `verification_uri`, `verification_uri_complete`, `expires_in` and `interval`. Show the code, then poll `tokenUrl` with `grant_type=urn:ietf:params:oauth:grant-type:device_code`:
- wait `interval` between polls (default 5 s, at least 1 s);
- `authorization_pending`: keep polling; `slow_down`: add 5 s to the interval;
- a network failure, 429 or 5xx: back off the same way;
- `access_denied` or `expired_token`: V5114, kept for the run, so nothing prompts again;
- stop at the device code's `expires_in`, capped at 15 minutes (10 when the server sends none).

Ctrl-C drops the future. The token cache's single fetch means one prompt per definition per run. The refresh token goes to the keychain.

**`TokenEndpoint::form`.** `form(request, url_key, fields)` posts a form and returns the status and the OAuth `error` code, limited to the RFC vocabulary so a token body is never kept; `token()` is `form("tokenUrl")` plus `parse`.

**Display port.** `Browser` gains `show_code(&DeviceCode)`, which refuses by default. `SystemBrowser` shows it only when `EngineBuilder::device_sign_in(true)` is set; the CLI sets that only for `vc run`, `vc call` and `vc load` when stderr is a terminal and `CI` is unset or empty (which catches CI systems that allocate a pty). It prints `Sign in for tvLogin: open <uri> and enter WDJB-MJHT (expires in 10 min)` to stderr and opens `verification_uri_complete`, else `verification_uri`, on a best-effort basis. The TUI, `vc ui`, MCP and the SDK sidecar refuse. A user code with a C0 or C1 control character (ESC included) or longer than 64 characters is never printed: the device type fails with V5114 `AuthError::Device{UnsafeCode}` before it asks the browser, and `SystemBrowser` refuses such a code too, as it refuses a page that is not http or https (`DeviceCode::showable`, D1556). The user code never reaches events, reports or history, and `device_code` never leaves the adapter.

## OAuth2 token exchange (RFC 8693)

**The grant.** POST to `tokenUrl`: `grant_type=urn:ietf:params:oauth:grant-type:token-exchange`, `subject_token`, `subject_token_type`; `actor_token` and `actor_token_type` when an actor is set; `requested_token_type`, `resource` (repeated), `audience` and `scope`. The client authenticates through `ClientAuth`, and may be left out entirely, as for `oauth2JwtBearer` (D1543, extends D802).

**Token types.** `accessToken`, `refreshToken`, `idToken`, `jwt`, `saml1` and `saml2` map to the §3 URNs (`urn:ietf:params:oauth:token-type:access_token`, …); a value holding `:` passes through as written; anything else is V2302. A response with `token_type: N_A` (§2.2.1) is sent as `Bearer`.

**Subject and actor from vars.** `subjectToken` and `actorToken` are settings, so the exchange's `AuthKey` already includes them: two subjects get two cache slots. The rendered values are hidden.

**Subject and actor from another auth.** The compiler turns `subjectAuth` and `actorAuth` into `AuthDef::token_from` (`subjectToken`/`actorToken` → `AuthRef`). `prepare` prepares each source with its own key and lease; `AuthStage::fetch` gets each source's credentials through the token cache first, takes the token after the scheme word of its `authorization` header (V5114 naming the source when it has none), puts it in the settings and runs the provider.
- The exchange's key also hashes each source's key (a keyed BLAKE3 hash, D168).
- The exchanged credentials go stale no later than their source (`TokenCache::stale_in`), so a refreshed subject gives a fresh exchange.
- A `refreshOn` drops only the exchange. A source failure is the source's own error, naming it.
- Auths that take tokens from each other in a loop would deadlock the single-fetch slots, so `vc check` refuses them (V2330).

## Diagnostics

| Code | Rule |
| --- | --- |
| V1005 | digest: `username`, `password`; oauth2DeviceCode: `deviceAuthorizationUrl`, `tokenUrl`, `clientId`; oauth2TokenExchange: `tokenUrl`, and one of `subjectToken`/`subjectAuth` |
| V2213 | `refreshBefore`/`refreshOn` on `digest` |
| V2214 | `subjectToken` with `subjectAuth`, or `actorToken` with `actorAuth` |
| V2211 | `actorTokenType` with no actor |
| V2302 | an `algorithm` or `qop` that is not known; a token type that is not a short name or a URI |
| V2002 | an unknown auth in `subjectAuth`/`actorAuth` |
| **V2329** | `subjectAuth` or `actorAuth` names an auth that gives no token: `basic`, `digest`, `apiKey`, `mtls`, `awsSigV4` |
| **V2330** | auth definitions take tokens from each other in a loop, a self-reference included |
| V5114 | new `AuthError` variants `Challenge` and `Device` (`NoTerminal`, `Denied`, `Expired`, `UnsafeCode`), each with its own help |

## Redaction

| Value | How |
| --- | --- |
| Digest `password` | the `Signer`'s hidden values (as D439); `authorization` masked by name and marked sensitive |
| HA1, session key, `response` | `Zeroizing`; never leave the signer and are not masked values (D439's reasoning) |
| Device refresh token, `refreshToken`, `subjectToken`, `actorToken` (rendered) | `Credentials::hidden`: masked, never sent |
| Exchanged and device access tokens | as today: `AuthStage::fetch` hides them, and the token after `Bearer ` |
| `device_code`, user code | never leave the adapter; the user code is shown on a terminal's stderr only |
| Literal `password`, `subjectToken`, `actorToken`, `refreshToken` in YAML | masked in every excerpt, as `clientSecret` is, in the tree and in the text fallback |

## vc check, `vc new auth`, schema, SDKs

- `AUTH_TYPES` gets the three types and `AUTH_NEEDS` grows to 16 entries. New shape keys: `algorithm`, `qop`, `deviceAuthorizationUrl`, `subjectToken`, `subjectTokenType`, `subjectAuth`, `actorToken`, `actorTokenType`, `actorAuth`, `requestedTokenType`, `resource`.
- `vc new auth`: `subjectToken` and `actorToken` are secrets; the optional keys are `algorithm`, `qop` (digest); `clientSecret`, `scopes`, `refreshToken` (device); `subjectAuth`, `audience`, `resource` (exchange).
- `schema/config.schema.json` is regenerated with `vc schema export --out schema`.
- The SDKs need nothing: auth definitions are config YAML, and both SDKs refer to an auth by ID (D1550).

## Mock

`bench/mock` gains `/digest/{algorithm}/{qop}` (user `ada`, password `lovelace`; `?uses=n` → stale, `?next=1` → nextnonce, `?offer=SHA-256,MD5`; 200 body `{user, nc, qop}`), `/oauth/device` and `/oauth/device/verify`, and the device-code and token-exchange grants on `/oauth/token`. Its verifiers are independent of the adapter; `md-5` is its dependency too.

## Decisions (Round 162)

| # | Decision |
| --- | --- |
| D1530 | Three `AuthTypes` entries: `digest`, `oauth2DeviceCode`, `oauth2TokenExchange`. |
| D1531 | `digest` keys, choosing a challenge, `standard` build only. |
| D1532 | The Digest answer per RFC 7616 §3.4; failures are V5114 `Challenge`. |
| D1533 | `ChallengeRetry` and the sign stage; the handshake does not count against `http.retry`. |
| D1534 | The per-run nonce cache in `token_cache.rs`. |
| D1535 | RFC 2069 only when no qop is offered. |
| D1536 | `RequestSigner::sign(request, &Signing)` and `challenge`, amending D434. |
| D1537 | `md-5` 0.11 and `sha2` 0.11; zeroized keys; RFC vectors. |
| D1538–D1541 | `oauth2DeviceCode`: keys, order, polling, display. |
| D1542–D1544 | `oauth2TokenExchange`: keys and URNs, no client, token sources. |
| D1545–D1547 | Redaction, checks, codes V2329 and V2330. |
| D1548–D1551 | Mock, docs, SDKs, later. |
| D1552–D1556 | Refinements while building: the device refusal's message and early `tokenUrl` check, where a device code may show, what `vc new auth` asks, a refused challenge failing only its own call, and a user code unsafe to print. |

The full text of each row is in `decision-log.md`, Round 162.

## PR split

1. Shapes, `AUTH_NEEDS`, `NEVER_STALE`, `link/token_exchange.rs` (V1005 one-of, V2214, V2211, V2302), literal masking; this note, the syntax-reference rows, the D-rows. Done.
2. Token sources: `AuthDef::token_from`, V2002, V2329, V2330. Done.
3. Port: `Signing`, `NonceUse`, `Challenge`, `RequestSigner::challenge`, `Credentials::hidden`, `AuthError::{Challenge, Device}`, `Browser::show_code`. Done.
4. Pure Digest core with `md-5` and the RFC vectors. Done.
5. Digest wiring: nonce map, `ChallengeRetry`, the registry entry. Done; `stale_in` landed with 10, its first user.
6. Digest mock and end to end; `digest.mdx`. Done.
7. Refactor: `kept.rs`, `TokenEndpoint::form`. Done.
8. Device provider. Done.
9. Device display, mock and end to end; `oauth2-device-code.mdx`. Done.
10. Token exchange in the executor and adapter. Done.
11. Token exchange mock and end to end; `vc new auth`, `oauth2-token-exchange.mdx`, the skills reference and `ui.md`. Done.
