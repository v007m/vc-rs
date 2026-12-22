//! `digest`: HTTP Digest (RFC 7616, #108). The challenge parser and the answer are pure; the
//! provider's signer answers the challenge the executor holds for each origin (D1530–D1537).

mod answer;
mod challenge;
mod provider;

pub use provider::DigestAuth;
