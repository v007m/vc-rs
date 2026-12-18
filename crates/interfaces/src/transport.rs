use std::time::Duration;

use async_trait::async_trait;
use vc_diagnostics::Code;
use vc_model::{Exchange, RenderedRequest, Size};

use crate::{AuthError, PluginError};

/// Sends one rendered request and returns the exchange with its timings.
///
/// It knows nothing of auth, retries, timeouts or per-host limits: those are layers of the
/// executor's request pipeline around it (D141). The HTTP adapter implements it; `vc-testkit`
/// has fakes, and every implementation runs `transport_suite` (D112).
#[async_trait]
pub trait Transport: Send + Sync {
    /// Sends `request` and reads the response body, decoded and capped at `ctx.body_limit`.
    ///
    /// Any status, 5xx included, is a successful exchange; checks decide what passes.
    ///
    /// # Errors
    ///
    /// A [`TransportError`] when no complete response arrived.
    async fn send(&self, request: RenderedRequest, ctx: &SendContext) -> Result<Exchange, TransportError>;
}

/// Per-request settings a transport needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub struct SendContext {
    /// The largest decoded body kept in memory; a larger one is [`TransportError::BodyTooLarge`].
    /// The cap applies after decoding, so a small compressed body cannot expand without bound.
    pub body_limit: Size,
    /// Which client certificate the TLS handshake presents.
    pub client_cert: CertChoice,
}

impl SendContext {
    /// The in-memory body cap used unless configured: 64 MiB.
    pub const DEFAULT_BODY_LIMIT: Size = Size::from_bytes(64 * 1024 * 1024);
}

impl Default for SendContext {
    fn default() -> Self {
        Self { body_limit: Self::DEFAULT_BODY_LIMIT, client_cert: CertChoice::Host }
    }
}

/// Which client certificate a request presents, if the server asks for one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_enums,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub enum CertChoice {
    /// The first client identity whose hosts match the URL's host (never the proxy's), or none.
    #[default]
    Host,
    /// This identity, whatever the host.
    Named(CertId),
    /// No certificate.
    Off,
}

/// Which client certificate a request sent, as a refusal (V5127) reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_enums,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub enum SentCert {
    /// None: no identity's hosts match the URL's host.
    Missing,
    /// None: the call turned client certificates off (`clientCert: none`).
    Off,
    /// The identity with this ID.
    Named(String),
}

impl SentCert {
    /// What a handshake with `host` that failed over this certificate adds: the identity the
    /// server rejected, that the call turned certificates off, or how to send one.
    #[must_use]
    pub fn advice(&self, host: &str) -> String {
        match self {
            Self::Named(id) => format!("the server rejected `{id}`"),
            Self::Off => "client certificates are off for this call (`clientCert: none`)".to_owned(),
            Self::Missing => format!(
                "no client certificate was sent: if the server requires one, add an `http.tls.clients` entry for `{host}`"
            ),
        }
    }
}

/// A client identity, as its position in the transport's list of identities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CertId(u32);

impl CertId {
    /// The identity at `index` in the transport's list.
    #[must_use]
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    /// Its position in the transport's list.
    #[must_use]
    pub const fn index(self) -> u32 {
        self.0
    }
}

/// Why no complete response arrived. Messages name hosts and reasons, never header values.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TransportError {
    /// The request cannot be sent as given: no host, an unsupported scheme, a bad header.
    #[error("cannot send the request: {reason}")]
    InvalidRequest {
        /// What is wrong with it.
        reason: String,
    },
    /// The host name did not resolve.
    #[error("cannot resolve {host}: {reason}")]
    Dns {
        /// The host name.
        host: String,
        /// What the resolver said.
        reason: String,
    },
    /// No TCP connection could be opened (to the host or to the proxy).
    #[error("cannot connect to {host}: {reason}")]
    Connect {
        /// The host, with its port.
        host: String,
        /// What went wrong.
        reason: String,
    },
    /// The TLS handshake failed, for example an untrusted certificate.
    #[error("TLS handshake with {host} failed: {reason}")]
    Tls {
        /// The host name.
        host: String,
        /// What went wrong.
        reason: String,
    },
    /// The exchange did not finish in time.
    #[error("no response within {}ms", after.as_millis())]
    Timeout {
        /// The limit that was reached.
        after: Duration,
    },
    /// The connection broke or the peer broke the protocol (reset, closed early, bad framing).
    #[error("the exchange failed: {reason}")]
    Protocol {
        /// What went wrong.
        reason: String,
    },
    /// The decoded body is larger than the limit.
    #[error("the response body is larger than {} bytes", limit.bytes())]
    BodyTooLarge {
        /// The limit that was passed.
        limit: Size,
    },
    /// The body could not be decoded with its `content-encoding`.
    #[error("cannot decode the {encoding} body: {reason}")]
    Decode {
        /// The content encoding.
        encoding: String,
        /// What went wrong.
        reason: String,
    },
    /// The auth layer could not obtain credentials for the request (V5114, or V5133 for a
    /// signing key).
    #[error("credentials could not be obtained: {0}")]
    Credentials(AuthError),
    /// A gRPC call's server did not agree to HTTP/2: TLS picked another protocol by ALPN, or a
    /// cleartext server did not answer the HTTP/2 preface (V5134).
    #[error("{host} did not agree to HTTP/2, which gRPC needs; check that the base URL is the gRPC port")]
    NoHttp2 {
        /// The host, with its port.
        host: String,
    },
    /// The server refused the client certificate, or the lack of one, with a TLS alert (V5127).
    #[error("TLS handshake with {host} failed with {alert} ({reason}); {}", sent.advice(host))]
    ClientCertRejected {
        /// The host name.
        host: String,
        /// The alert's name, such as `unknown_ca`.
        alert: String,
        /// What the alert means.
        reason: String,
        /// The certificate that was sent, if any.
        sent: SentCert,
    },
    /// An executor plugin failed the call: it answered an error, stopped or broke the protocol
    /// (V5118), or cannot be confined (V5119).
    #[error("{0}")]
    Plugin(PluginError),
    /// An executor plugin's `executor/send` answer is not a response (V5141).
    #[error("plugin `{plugin}`'s `executor/send` answer is not a response: {reason}")]
    NotAResponse {
        /// The plugin's ID.
        plugin: String,
        /// What is wrong with the answer.
        reason: String,
    },
    /// The rendered request holds the value of a secret the lock does not grant the plugin
    /// (V5142); nothing is sent. It names the secret, never its value.
    #[error(
        "the request to plugin `{plugin}` holds the value of secret `{secret}`, which `vibranium.lock` does not \
         grant it; nothing was sent: list `{secret}` under the plugin's `permissions.secrets` and run `vc plugin \
         add` again, or leave it out of the request"
    )]
    Ungranted {
        /// The plugin's ID.
        plugin: String,
        /// The secret's name.
        secret: String,
    },
}

impl TransportError {
    /// The diagnostic code a failed step reports: V5104 for a timeout, the [`AuthError`]'s code
    /// for credentials, V5127 for a refused client certificate, V5134 for a gRPC server without
    /// HTTP/2, the [`PluginError`]'s code for a plugin's failure, V5141 for a plugin's answer that
    /// is not a response, V5142 for a secret its plugin is not granted and V5105 for the rest.
    #[must_use]
    pub const fn code(&self) -> Code {
        match self {
            Self::Timeout { .. } => Code::V5104,
            Self::Credentials(error) => error.code(),
            Self::ClientCertRejected { .. } => Code::V5127,
            Self::NoHttp2 { .. } => Code::V5134,
            Self::Plugin(error) => error.code(),
            Self::NotAResponse { .. } => Code::V5141,
            Self::Ungranted { .. } => Code::V5142,
            _ => Code::V5105,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use vc_diagnostics::Code;
    use vc_model::Size;

    use super::{CertChoice, CertId, SendContext, SentCert, TransportError};
    use crate::{AuthError, PluginError};

    #[test]
    fn a_timeout_is_v5104_and_everything_else_v5105() {
        assert_eq!(TransportError::Timeout { after: Duration::from_millis(5) }.code(), Code::V5104);
        let others = [
            TransportError::InvalidRequest { reason: "r".into() },
            TransportError::Dns { host: "h".into(), reason: "r".into() },
            TransportError::Connect { host: "h".into(), reason: "r".into() },
            TransportError::Tls { host: "h".into(), reason: "r".into() },
            TransportError::Protocol { reason: "r".into() },
            TransportError::BodyTooLarge { limit: Size::from_bytes(1) },
            TransportError::Decode { encoding: "gzip".into(), reason: "r".into() },
        ];
        assert!(others.iter().all(|e| e.code() == Code::V5105));
    }

    #[test]
    fn a_grpc_server_without_http2_is_v5134_and_names_the_host() {
        let error = TransportError::NoHttp2 { host: "orders:443".into() };
        assert_eq!(error.code(), Code::V5134);
        assert_eq!(
            error.to_string(),
            "orders:443 did not agree to HTTP/2, which gRPC needs; check that the base URL is the gRPC port"
        );
    }

    #[test]
    fn missing_credentials_are_v5114_and_say_why() {
        let error = TransportError::Credentials(AuthError::Rejected { auth: "svc".into(), status: 401 });
        assert_eq!(error.code(), Code::V5114);
        assert_eq!(error.to_string(), "credentials could not be obtained: the token endpoint for `svc` answered 401");
    }

    #[test]
    fn a_refused_certificate_is_v5127_and_says_what_was_sent() {
        let rejected = |sent: SentCert| TransportError::ClientCertRejected {
            host: "pay.test".into(),
            alert: "unknown_ca".into(),
            reason: "it doesn't trust the issuer".into(),
            sent,
        };
        assert_eq!(rejected(SentCert::Missing).code(), Code::V5127);
        let failed = "TLS handshake with pay.test failed with unknown_ca (it doesn't trust the issuer); ";
        assert_eq!(
            rejected(SentCert::Named("payments".into())).to_string(),
            format!("{failed}the server rejected `payments`")
        );
        assert_eq!(
            rejected(SentCert::Missing).to_string(),
            format!(
                "{failed}no client certificate was sent: if the server requires one, add an `http.tls.clients` entry \
                 for `pay.test`"
            )
        );
        assert_eq!(
            rejected(SentCert::Off).to_string(),
            format!("{failed}client certificates are off for this call (`clientCert: none`)")
        );
    }

    #[test]
    fn a_plugin_s_failures_keep_their_codes_and_never_show_a_secret_s_value() {
        let crashed = PluginError::Crashed { plugin: "kv".into(), reason: "exit 1".into() };
        assert_eq!(TransportError::Plugin(crashed.clone()).code(), Code::V5118);
        assert_eq!(TransportError::Plugin(crashed).to_string(), "plugin `kv` stopped: exit 1");
        let unconfined = PluginError::Unconfined { plugin: "kv".into(), reason: "no sandbox".into() };
        assert_eq!(TransportError::Plugin(unconfined).code(), Code::V5119);
        let shapeless = TransportError::NotAResponse { plugin: "kv".into(), reason: "`status` is not a number".into() };
        assert_eq!(shapeless.code(), Code::V5141);
        assert_eq!(
            shapeless.to_string(),
            "plugin `kv`'s `executor/send` answer is not a response: `status` is not a number"
        );
        let ungranted = TransportError::Ungranted { plugin: "kv".into(), secret: "DB_PASSWORD".into() };
        assert_eq!(ungranted.code(), Code::V5142);
        assert!(ungranted.to_string().starts_with(
            "the request to plugin `kv` holds the value of secret `DB_PASSWORD`, which `vibranium.lock` does not grant"
        ));
    }

    #[test]
    fn messages_name_the_limits() {
        assert_eq!(
            TransportError::Timeout { after: Duration::from_millis(250) }.to_string(),
            "no response within 250ms"
        );
        let large = TransportError::BodyTooLarge { limit: Size::from_bytes(10) };
        assert_eq!(large.to_string(), "the response body is larger than 10 bytes");
    }

    #[test]
    fn the_default_body_limit_is_64_mib() {
        assert_eq!(SendContext::default().body_limit.bytes(), 64 * 1024 * 1024);
    }

    #[test]
    fn the_default_certificate_is_chosen_by_host() {
        assert_eq!(SendContext::default().client_cert, CertChoice::Host);
        assert_eq!(CertId::new(3).index(), 3);
    }
}
