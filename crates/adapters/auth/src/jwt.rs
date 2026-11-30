//! Signed JWTs (#107, D771–D779): [`Alg`] names a signing algorithm, [`SigningKey`] reads a
//! key for it (a PEM, a JWK or, for HS*, the secret) and signs, and [`mint`] makes the compact
//! token from a [`header`] and the [`claims`] vc stamps. The `jwt` provider uses them.

mod key;
mod mint;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod vectors;

#[cfg_attr(not(test), expect(unused_imports, reason = "the jwt provider uses them in the next PR (#107 PR 3)"))]
pub use key::{Alg, KeyError, SigningKey};
#[cfg_attr(not(test), expect(unused_imports, reason = "the jwt provider uses them in the next PR (#107 PR 3)"))]
pub use mint::{Object, Stamp, claims, header, jti, mint};
