//! Auth types: `basic`, `bearer`, `apiKey`, the OAuth 2.0 grants, `flow` (D106), `mtls`, which
//! adds nothing because the HTTP client presents its certificate (D350), `awsSigV4`, whose
//! credentials sign each request as it leaves ([`AwsSigV4`], D434), `digest`, whose signer
//! answers the server's challenge ([`DigestAuth`], RFC 7616), and `plugin`, the
//! credentials an auth plugin returns ([`PluginAuth`]), `jwt`, a token it mints and signs
//! ([`JwtAuth`], D771), and `oauth2JwtBearer`, which trades such a token for an access token, and `oauth2TokenExchange`,
//! which trades another token for one (RFC 8693).
//!
//! Each type implements `vc_interfaces::AuthProvider` and is one entry in the [`AuthTypes`]
//! registry, which is itself a provider handing each request to the entry for its `type`.
//! Token endpoints are reached through the injected `Transport`; the authorization code type
//! signs in through the `Browser` port and keeps refresh tokens through the `Keychain` port, and
//! the device code type ([`DeviceCodeAuth`]) shows its code through the same port and keeps them
//! the same way.
//! Nothing here caches: the executor's token cache does. The WebAssembly build has no browser
//! sign-in and signs no JWT ([`AuthTypes::headless`]): it cannot listen for the redirect, and
//! `ring` is not built for it.

#[cfg(not(target_family = "wasm"))]
mod code;
#[cfg(not(target_family = "wasm"))]
mod device;
#[cfg(not(target_family = "wasm"))]
mod digest;
#[cfg(not(target_family = "wasm"))]
mod exchange;
mod fixed;
#[cfg(not(target_family = "wasm"))]
mod jwt;
#[cfg(not(target_family = "wasm"))]
mod kept;
mod oauth;
mod plugin;
#[cfg(not(target_family = "wasm"))]
mod redirect;
mod registry;
mod sigv4;
#[cfg(test)]
mod testing;
mod token;

#[cfg(not(target_family = "wasm"))]
pub use code::AuthorizationCode;
#[cfg(not(target_family = "wasm"))]
pub use device::DeviceCodeAuth;
#[cfg(not(target_family = "wasm"))]
pub use digest::DigestAuth;
pub use fixed::{ApiKey, Basic, Bearer, Flow, Mtls};
#[cfg(not(target_family = "wasm"))]
pub use jwt::JwtAuth;
pub use oauth::{ClientCredentials, PasswordGrant, RefreshGrant};
pub use plugin::PluginAuth;
#[cfg(not(target_family = "wasm"))]
pub use registry::AuthPorts;
pub use registry::AuthTypes;
pub use sigv4::AwsSigV4;
