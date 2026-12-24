//! The auth definitions of `vibranium.config.yaml`.

use super::common;
use super::common::{METHODS, TEMPLATES, TEXTS, VARS};
use super::types;
use super::types::{Scope, Shape, Ty};
use super::{Renamed, renamed, renamed_value};

/// The auth types (see Authentication).
const AUTH_TYPES: &[&str] = &[
    "basic",
    "bearer",
    "apiKey",
    "oauth2ClientCredentials",
    "oauth2Password",
    "oauth2AuthorizationCode",
    "oauth2RefreshToken",
    "flow",
    "plugin",
    "mtls",
    "awsSigV4",
    "jwt",
    "oauth2JwtBearer",
    "digest",
    "oauth2DeviceCode",
    "oauth2TokenExchange",
];

/// The algorithms a `digest` answers with (RFC 7616 section 3.3, D1531).
const DIGEST_ALGORITHMS: &[&str] = &["MD5", "MD5-sess", "SHA-256", "SHA-256-sess", "SHA-512-256", "SHA-512-256-sess"];

/// The algorithms a `jwt` signs with (D772); `none` is not one.
const JWT_ALGS: &[&str] =
    &["HS256", "HS384", "HS512", "RS256", "RS384", "RS512", "PS256", "PS384", "PS512", "ES256", "ES384"];

shape! {
    auth = Shape::new("auth", "An auth definition; the keys used depend on `type`", &[
        types::key("id", Ty::Id).required().doc("Referenced as `auth: <id>`").example("shopOauth"),
        types::key("name", Ty::Template).doc("Display name; for `apiKey` and `jwt`, the header or query name"),
        types::key("type", Ty::Enum(AUTH_TYPES)).required().doc("The scheme"),
        types::key("vars", VARS).doc("Values for the auth's templates"),
        types::key("username", Ty::Template).doc("`basic`, `oauth2Password`, `digest`"),
        types::key("password", Ty::Template).doc("`basic`, `oauth2Password`, `digest`"),
        types::key("token", Ty::Template).doc("`bearer`: a fixed token"),
        types::key("in", Ty::Enum(&["header", "query"])).doc("`apiKey`, `jwt`: where the key or token goes"),
        types::key("value", Ty::Template).doc("`apiKey`: the key"),
        types::key("tokenUrl", Ty::Template).doc("`oauth2*`, `oauth2JwtBearer`: token endpoint"),
        types::key("authorizationUrl", Ty::Template).doc("`oauth2AuthorizationCode`: authorization endpoint"),
        types::key("clientId", Ty::Template).doc("`oauth2*`: client ID"),
        types::key("clientSecret", Ty::Template).doc("`oauth2*`: client secret, where the server wants one (V2318)"),
        types::key("refreshToken", Ty::Template)
            .doc("`oauth2RefreshToken`: long-lived refresh token; `oauth2DeviceCode`: used instead of signing in, when not empty"),
        types::key("scopes", TEXTS).doc("`oauth2*`: scopes requested"),
        types::key("audience", Ty::Template).doc("`oauth2*`: audience"),
        types::key("pkce", Ty::Bool).doc("`oauth2AuthorizationCode`: use PKCE"),
        types::key("redirectPort", Ty::Int).doc("`oauth2AuthorizationCode`: local redirect port"),
        types::key("requests", Ty::List(&Ty::Obj(flow_step))).doc("`flow`: the requests that produce credentials"),
        types::key("apply", Ty::Obj(apply)).doc("`flow`: what is added to each request"),
        types::key("expiresIn", Ty::Template).doc("`flow`, `jwt`: a duration, when the credentials go stale; `oauth2JwtBearer`: how long its assertion is good for; a template is fine"),
        types::key("refreshBefore", Ty::Duration).default("1m").doc("`flow`, `jwt`, `plugin`, `oauth2*`: fetch the credentials again this long before expiry"),
        types::key("refreshOn", Ty::Status).default("401").doc("`flow`, `jwt`, `plugin`, `oauth2*`: statuses that fetch the credentials again: codes or classes such as `4xx`"),
        types::key("plugin", Ty::Ref).doc("`plugin`: the auth plugin"),
        types::key("config", Ty::Value).doc("`plugin`: its settings"),
        types::key("region", Ty::Template).doc("`awsSigV4`: the signing region").example("us-east-1"),
        types::key("service", Ty::Template).doc("`awsSigV4`: the signing name").example("execute-api"),
        types::key("accessKeyId", Ty::Template).doc("`awsSigV4`: the access key ID"),
        types::key("secretAccessKey", Ty::Template).doc("`awsSigV4`: the secret access key"),
        types::key("sessionToken", Ty::Template).doc("`awsSigV4`: a temporary credential's token; empty sends none"),
        types::key("payloadSigning", Ty::Enum(&["signed", "unsigned"])).default("signed")
            .doc("`awsSigV4`: `unsigned` signs `UNSIGNED-PAYLOAD` instead of the body's hash"),
        types::key("alg", Ty::Enum(JWT_ALGS)).doc("`jwt`, `oauth2JwtBearer`: the signing algorithm").example("RS256"),
        types::key("key", Ty::Template)
            .doc("`jwt`, `oauth2JwtBearer`: the signing key, PEM or JWK, or an HS* secret (V4015)"),
        types::key("keyId", Ty::Template).doc("`jwt`, `oauth2JwtBearer`: the header's `kid`"),
        types::key("claims", VARS).doc("`jwt`, `oauth2JwtBearer`: the claims; `iat`, `exp` and `jti` are set unless written"),
        types::key("headers", VARS).doc("`jwt`, `oauth2JwtBearer`: more header fields; not `alg`"),
        types::key("prefix", Ty::Template).default("Bearer").doc("`jwt`: written before the token; `none` writes none"),
        types::key("clientAssertion", Ty::Obj(client_assertion))
            .doc("`oauth2*`: sign a JWT to authenticate the client instead of `clientSecret`"),
        types::key("algorithm", Ty::Enum(DIGEST_ALGORITHMS)).doc("`digest`: answer only challenges of this algorithm"),
        types::key("qop", Ty::Enum(&["auth", "auth-int"])).doc("`digest`: answer only with this quality of protection"),
        types::key("deviceAuthorizationUrl", Ty::Template).doc("`oauth2DeviceCode`: device authorization endpoint"),
        types::key("subjectToken", Ty::Template).doc("`oauth2TokenExchange`: the token to exchange"),
        types::key("subjectAuth", common::AUTH).doc("`oauth2TokenExchange`: the auth whose token is exchanged"),
        types::key("subjectTokenType", Ty::Template).default("accessToken")
            .doc("`oauth2TokenExchange`: `accessToken`, `refreshToken`, `idToken`, `jwt`, `saml1`, `saml2` or a URI"),
        types::key("actorToken", Ty::Template).doc("`oauth2TokenExchange`: the token of the party acting"),
        types::key("actorAuth", common::AUTH).doc("`oauth2TokenExchange`: the auth whose token is the actor's"),
        types::key("actorTokenType", Ty::Template).default("accessToken").doc("`oauth2TokenExchange`: the actor token's type"),
        types::key("requestedTokenType", Ty::Template).doc("`oauth2TokenExchange`: the type of token wanted back"),
        types::key("resource", Ty::List(&Ty::Template)).doc("`oauth2TokenExchange`: where the token will be used"),
        types::key("clientCert", Ty::Ref).doc("An `http.tls.clients` ID sent with every request; `none` sends none")
            .example("partnerCert"),
    ])
    .renamed(&[
        renamed("steps", Renamed::Key("requests"), "D853"),
        renamed("authorizeUrl", Renamed::Key("authorizationUrl"), "D884"),
        renamed_value("type", ("oauth2Refresh", "oauth2RefreshToken"), "D884"),
        renamed("cache", Renamed::Removed("an auth's token is always cached until it expires, so the key had no effect"), "D874"),
        renamed("payload", Renamed::Key("payloadSigning"), "D883"),
    ])
}

shape! {
    client_assertion = Shape::new("clientAssertion", "A JWT the client authenticates with (`private_key_jwt`)", &[
        types::key("alg", Ty::Enum(JWT_ALGS)).required().doc("The signing algorithm").example("ES256"),
        types::key("key", Ty::Template).required().doc("The signing key, PEM or JWK, or an HS* secret (V4015)"),
        types::key("keyId", Ty::Template).doc("The header's `kid`"),
        types::key("claims", VARS).doc("Claims added to `iss`, `sub`, `aud`, `exp` and `jti`, or written over them"),
        types::key("headers", VARS).doc("More header fields; not `alg`"),
        types::key("expiresIn", Ty::Duration).default("1m").doc("How long each assertion is good for"),
    ])
}

shape! {
    flow_step = Shape::new("flowRequest", "One request of a flow auth", &[
        types::key("id", Ty::Id).doc("Names the request").example("login"),
        types::key("method", Ty::Enum(METHODS)).default("GET").doc("HTTP method"),
        types::key("url", Ty::Template).required().doc("The whole URL").example("${var.identityUrl}/login"),
        types::key("headers", TEMPLATES).doc("Request headers"),
        types::key("query", TEMPLATES).doc("Query string"),
        types::key("body", Ty::Value).doc("Request body"),
        types::key("expect", Ty::Obj(common::expect)).scope(Scope::CALL).doc("Checks on the response"),
        types::key("save", VARS).scope(Scope::CALL).doc("Values for later requests and `apply`"),
        types::key("timeout", Ty::Duration).default("defaults.timeout").doc("Per request attempt").example("5s"),
    ])
}

shape! {
    apply = Shape::new("apply", "What a flow auth adds to each request", &[
        types::key("headers", TEMPLATES).doc("Headers"),
        types::key("query", TEMPLATES).doc("Query parameters"),
        types::key("cookies", TEMPLATES).doc("Cookies"),
    ])
}

#[cfg(test)]
#[path = "auth_tests.rs"]
mod tests;
