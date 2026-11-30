//! Signed JWTs (#107, D771–D779): [`Alg`] names a signing algorithm, [`SigningKey`] reads a
//! key for it (a PEM, a JWK or, for HS*, the secret) and signs, and [`mint`] makes the compact
//! token from a [`header`] and the [`claims`] vc stamps. [`JwtAuth`] is the `jwt` auth type and
//! signs the token endpoint's assertions; [`JwtBearer`] is the `oauth2JwtBearer` grant.

mod bearer;
mod key;
mod mint;
mod provider;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod vectors;

pub use bearer::JwtBearer;
pub use key::{Alg, KeyError, SigningKey};
pub use mint::{Object, Stamp, claims, header, jti, mint};
pub use provider::JwtAuth;
