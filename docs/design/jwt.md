# Signed JWTs: the `jwt` and `oauth2JwtBearer` auth types (#107)

Status: approved by Sarath on 30 November 2026 (Round 113, D771–D779). PR 1 (shape, checks and codes) is built, with refinements D792–D794. PR 2 (key reading and minting in `vc-adapter-auth`'s `jwt` module, checked against the RFC 7515 appendix A and RFC 7520 section 4 examples in `crates/adapters/auth/tests/jwt/`) is built. PR 3 (the `jwt` provider, registered in the engine, with the mock's `/jwt/verify` and an end-to-end run) is built, with refinements D795–D800 (Round 116). PR 4 (`oauth2JwtBearer` and `clientAssertion`, with the mock's `/jwt/token`, end-to-end runs and the site pages) is built, with refinements D801–D807 (Round 117).

## Goal and scope

Let a test call an api that takes a self-signed JWT, or a token endpoint that takes one (Google service accounts, Salesforce, Okta and Azure AD `private_key_jwt` clients), with no hook. It is two more entries in the `AuthTypes` registry and one optional key on the existing `oauth2*` types.

- `jwt` mints a token and sends it: claims `iss`, `sub`, `aud`, `iat`, `exp`, `nbf`, `jti`, plus any custom claims from vars, signed with HS256/384/512, RS256/384/512, PS256/384/512, or ES256/384. It is sent as `Authorization: Bearer <jwt>` or in a named header, and minted again before `exp`.
- `oauth2JwtBearer` posts the minted JWT as an assertion grant (RFC 7523 section 2.1) and uses the access token it gets back.
- `clientAssertion` on any `oauth2*` type authenticates the client with a JWT instead of `clientSecret` (`private_key_jwt`, RFC 7523 section 2.2).
- Keys come from secrets, as PEM (PKCS#8, or PKCS#1 for RSA) or as a JWK. The redactor masks the key and every minted token.

Out of scope: verifying or decoding JWTs a server returns (a check, later: `jwt` pipe), JWE encryption, EdDSA (ring supports it; added when someone asks), and keys held in a KMS or HSM.

## Syntax by example

```yaml
# vibranium.config.yaml
auth:
  - id: partnerJwt
    type: jwt
    alg: RS256
    key: ${secret.PARTNER_SIGNING_KEY}       # PEM or JWK JSON
    keyId: ${var.partnerKeyId}               # the header's `kid`, optional
    claims:
      iss: vibranium-tests
      sub: ${var.userId}
      aud: https://api.partner.example
      tenant: ${var.tenantId}                # any custom claim
    expiresIn: 5m                            # exp = iat + 5m; default 5m

  - id: googleService
    type: oauth2JwtBearer
    tokenUrl: https://oauth2.googleapis.com/token
    alg: RS256
    key: ${secret.GOOGLE_SA_KEY}
    claims:
      iss: ${var.serviceAccountEmail}
      scope: https://www.googleapis.com/auth/cloud-platform
      aud: https://oauth2.googleapis.com/token

  - id: oktaClient
    type: oauth2ClientCredentials
    tokenUrl: ${var.oktaUrl}/oauth2/v1/token
    clientId: ${var.oktaClientId}
    clientAssertion:                         # instead of clientSecret
      alg: ES256
      key: ${secret.OKTA_CLIENT_KEY}
    scopes: [orders.read]
```

`jwt` also takes `in: header` (the default) with `name` (default `authorization`) and `prefix` (default `Bearer`; `prefix: none` sends the bare token).

## Semantics

- **Claims.** `claims` is a map rendered like every other auth setting, so it reads vars and secrets. vc sets `iat` (now, from the `Clock` port), `exp` (`iat` + `expiresIn`) and `jti` (a fresh UUID v4 from the `Random` port) unless `claims` names them. An explicit `exp` or `iat` turns re-minting off; the token is then used as written until the run ends. A written `iat` that is not a whole number of seconds is V5114 (`claims.iat: a whole number of seconds`) unless `exp` is written too, since vc counts `exp` from it. Values keep their YAML type: a number stays a number and a list stays a list (`aud: [a, b]`).
- **Header.** `{"alg": …, "typ": "JWT"}`, plus `kid` from `keyId`. `headers:` adds other header fields (`x5t`, `cty`), but `alg` cannot be overridden (V2322 on the key, D797).
- **For `clientAssertion`.** The defaults follow RFC 7523 section 3: `iss` and `sub` are `clientId`, `aud` is `tokenUrl`, `exp` is 1 minute, and a fresh `jti` is used on every token request. `claims` adds to or replaces them. The form carries `client_assertion_type=urn:ietf:params:oauth:client-assertion-type:jwt-bearer` and `client_assertion`, plus `client_id`. With `clientAssertion` set, `clientSecret` is V2318 (both set).
- **For `oauth2JwtBearer`.** It posts `grant_type=urn:ietf:params:oauth:grant-type:jwt-bearer` and `assertion`, plus `scope` from `scopes` when the definition has them. The client authenticates as the other `oauth2*` types do (Basic with `clientSecret`, `clientAssertion`, or no client at all, as Google expects). A refused request is V5114, as for the other grants.
- **Re-minting.** A `jwt` returns credentials that expire at `exp`, so the token cache (D193) mints a new one `refreshBefore` (default `1m`, capped at half the lifetime) ahead of expiry. Each mint is a fresh signature with a fresh `jti`. `oauth2JwtBearer` caches the access token it receives, not the assertion.
- **Keys.** These forms are accepted:

  | Key form | Accepted for |
  | --- | --- |
  | `-----BEGIN PRIVATE KEY-----` (PKCS#8) | RSA and EC |
  | `-----BEGIN RSA PRIVATE KEY-----` (PKCS#1) | RSA |
  | A JWK JSON object | `kty: RSA` (with `n`, `e`, `d`, `p`, `q`, `dp`, `dq`, `qi`), `kty: EC` (`crv`, `x`, `y`, `d`) and `kty: oct` (`k`) |
  | Any other text | HS* only, as the raw secret |

  An HS* secret of fewer bytes than its hash size is V3210 (a warning: RFC 7518 section 3.2). A SEC1 `EC PRIVATE KEY` is refused with a `fix:` that names `openssl pkcs8 -topk8 -nocrypt`. A key that does not match `alg` (for example an EC key with `RS256`, or a P-384 key with `ES256`) fails the first call with V5133 and the key's form, never its bytes. When the key is a literal in YAML rather than a `${secret.…}`, `vc check` reports V4015: signing keys belong in secrets.
- **Shape checks.** `vc check` reports a missing `alg` or `key` as V1005, and an unknown `alg` value as V1002 with a did-you-mean. `oauth2JwtBearer` also needs `tokenUrl` and `claims.iss`.
- **Redaction.** The rendered `key` is a secret like any `${secret.…}`. Each minted JWT is added to the redactor before it leaves the provider, so the header, `--reporter json` and history show `Bearer ••••`. The claims are not secret themselves, but the token as a whole is.

## Architecture

- **Crypto crate: `ring` 0.17, as a direct dependency of `vc-adapter-auth`.** It is already in the tree through rustls, rustls-webpki and rcgen, so cargo-deny passes unchanged: no new licence, and no new advisory surface. It has every algorithm listed (`hmac::HMAC_SHA*`, `signature::RSA_PKCS1_SHA*`, `RSA_PSS_SHA*`, `ECDSA_P256_SHA256_FIXED_SIGNING`, `ECDSA_P384_SHA384_FIXED_SIGNING`) and every key form (`RsaKeyPair::from_pkcs8`, `from_der`, `from_components`; `EcdsaKeyPair::from_pkcs8`, `from_private_key_and_public_key`).
  - The alternatives are worse. `jsonwebtoken` 10 needs a backend: `rust_crypto` pulls in the `rsa` crate, which carries RUSTSEC-2023-0071 (Marvin), and `aws_lc_rs` needs a C and CMake build.
  - The `pem` crate (already in the tree) reads PEM, and `serde_json` reads a JWK.
- **Files.** In `crates/adapters/auth/src/jwt/`:
  - `key.rs`: a key text becomes a `SigningKey` enum per family (ring key pair or HMAC key), checked against `alg`.
  - `mint.rs`: header plus claims become `base64url.base64url.signature`. This part is pure, apart from ring's `SystemRandom` for ECDSA and PSS.
  - `provider.rs`: the `JwtAuth` provider.
  - `bearer.rs`: the `oauth2JwtBearer` grant.
  - `token.rs`: grows a `ClientAuth` strategy (`Basic`, `Assertion`, `Public`, `Anonymous`) in place of the `Option<clientSecret>` `match`, and the `JwtSigner` trait that `JwtAuth` implements, so the endpoint can sign without naming the `jwt` module (D801, D802).
- **Injection.** `AuthTypes::standard(AuthPorts { transport, keychain, clock, random })` registers both types (D805). `JwtAuth::new(clock, random)`; it sends nothing itself, so it takes no transport. The engine's `EngineBuilder` passes the run's `Clock` and a fresh random source (D795), so tests mint at a fixed time with a fixed `jti` by injecting their own. No new port is needed: `Credentials::header(..).expiring(..)` and `CachingAuthProvider` already re-acquire before expiry.
- **Compiler.** The shape entries for the two types and for `clientAssertion` are added. V2318, V3210 and V4015 are compiler rules.

## Decisions (Round 113)

| # | Decision |
| --- | --- |
| D771 | Two new auth types, `jwt` (mint and send) and `oauth2JwtBearer` (RFC 7523 assertion grant), plus `clientAssertion` (`private_key_jwt`) on every `oauth2*` type. |
| D772 | Algorithms: HS256/384/512, RS256/384/512, PS256/384/512, ES256 and ES384. EdDSA, ES512 and `none` are not supported (`none` is refused by name). |
| D773 | Crypto crate: `ring` 0.17, already in the tree, as a direct dependency of `vc-adapter-auth`. No `jsonwebtoken`, `rsa`, `p256` or `aws-lc-rs`. |
| D774 | Key forms: PKCS#8 PEM, PKCS#1 PEM for RSA, JWK (`RSA`, `EC`, `oct`), and raw text for HS*. SEC1 is refused with a conversion `fix:`. |
| D775 | Claims: `iat`, `exp` (`expiresIn`, default 5m) and `jti` (UUID v4) are set unless written. Writing `exp` or `iat` turns re-minting off. Claim values keep their YAML types. |
| D776 | Sending: `in: header`, `name` (default `authorization`) and `prefix` (default `Bearer`, `none` for bare). Minted again through the token cache, `refreshBefore` ahead of `exp`. |
| D777 | `clientAssertion` defaults per RFC 7523 section 3 (`iss` and `sub` = `clientId`, `aud` = `tokenUrl`, 1 minute, fresh `jti` per request). Setting it with `clientSecret` is V2318. |
| D778 | New codes: V2318 (`clientAssertion` with `clientSecret`), V3210 (HS* secret shorter than its hash), V4015 (a literal signing key outside secrets), V5133 (the key cannot be read or does not fit `alg`; names the form, never the bytes). |
| D779 | Redaction: the rendered key and every minted token go to the redactor before they leave the provider. |

## Test plan

- **Known-answer vectors.**
  - RFC 7515 Appendix A.1 (HS256) and A.2 (RS256) give the exact signing input and signature; our minting must produce them byte for byte.
  - A.3 (ES256) and A.4 (ES512, used only as a negative test) are verified with the RFC's public key, because ECDSA signs with a random nonce.
  - RFC 7520 section 4 covers RS256, PS384 and ES512 examples. PS* are checked by verifying our signature with ring's verifier.
  - The vectors are vendored as data in `crates/adapters/auth/tests/jwt/`, with PEM forms of the RFC keys.
- **Unit tests.** Each key form for each family, and every mismatch (V5133). Claim defaults and overrides. Type-preserving claims. `kid` and extra headers. A refusal of `alg` in `headers`.
- **Integration tests.** The mock server gains `/jwt/verify`, which checks the signature with a test public key, `exp` and `aud`, and returns the claims. It also gains `/jwt/token`, an RFC 7523 token endpoint that verifies the assertion or `client_assertion`.
- **E2E.** `vc run` with each new type against the mock. A fixed clock shows a token minted again after `exp` minus `refreshBefore`. The minted token never appears in `--reporter json` or history.
- **Site.** Each auth example in the site docs is checked, per the exhaustive-tests rule.

## PR split (each under about 400 changed lines of code; the vectors are data)

1. Shape, compiler rules and codes; the syntax-reference auth table and this note.
2. `jwt/key.rs` and `jwt/mint.rs` with the KAT vectors.
3. The `jwt` provider, redaction, mock `/jwt/verify` and e2e.
4. `ClientAuth` strategy, `clientAssertion`, `oauth2JwtBearer`, mock token endpoint and e2e; site pages.
