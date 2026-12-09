//! `vc version --check` (D1021): asks GitHub for the latest release of vc and says whether it is
//! newer than the running one. Only that command asks; vc never looks for updates on its own.

use http::header::{ACCEPT, USER_AGENT};
use http::{HeaderValue, Method, Uri};
use serde_json::Value;
use vc_interfaces::SendContext;
use vc_model::RenderedRequest;

use crate::{Engine, EngineError};

/// The latest published release; drafts and pre-releases are never "latest".
const LATEST: &str = "https://api.github.com/repos/v007m/vc-rs/releases/latest";

impl Engine {
    /// The version of the latest release when it is newer than `current`, else `None`. The
    /// request goes through the run's transport, so a proxy setting applies.
    ///
    /// # Errors
    ///
    /// [`EngineError::Release`] when GitHub cannot be reached or answers with something that
    /// names no version.
    pub async fn newer_release(&self, current: &str) -> Result<Option<String>, EngineError> {
        let latest = self.latest_release(current).await?;
        Ok(newer(&latest, current).then_some(latest))
    }

    /// The version the latest release's tag names, without its `v`.
    async fn latest_release(&self, current: &str) -> Result<String, EngineError> {
        let failed = |reason: String| EngineError::Release { reason };
        let mut request = RenderedRequest::new(Method::GET, Uri::from_static(LATEST));
        let agent = HeaderValue::from_str(&format!("vc/{current}")).map_err(|error| failed(error.to_string()))?;
        request.headers.insert(USER_AGENT, agent);
        request.headers.insert(ACCEPT, HeaderValue::from_static("application/vnd.github+json"));
        let transport = self.import_transport().await?;
        let exchange =
            transport.send(request, &SendContext::default()).await.map_err(|error| failed(error.to_string()))?;
        let status = exchange.response.status;
        if !status.is_success() {
            return Err(failed(format!("GitHub answered {status}")));
        }
        tag_version(&exchange.response.body).ok_or_else(|| failed("GitHub's answer names no release tag".to_owned()))
    }
}

/// The version in a release's `tag_name`: `v0.2.0` gives `0.2.0`.
fn tag_version(body: &[u8]) -> Option<String> {
    let release: Value = serde_json::from_slice(body).ok()?;
    let tag = release.get("tag_name")?.as_str()?;
    let version = tag.strip_prefix('v').unwrap_or(tag);
    parts(version).map(|_| version.to_owned())
}

/// Whether `latest` is a later version than `current`: the numbers compare in order, and at
/// equal numbers a release is later than a pre-release of it (`0.2.0` after `0.2.0-rc.1`).
fn newer(latest: &str, current: &str) -> bool {
    match (parts(latest), parts(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

/// `major.minor.patch` as numbers, then whether it is a release rather than a pre-release.
fn parts(version: &str) -> Option<(Vec<u64>, bool)> {
    let (numbers, pre) = version.split_once('-').map_or((version, None), |(numbers, pre)| (numbers, Some(pre)));
    let numbers = numbers.split('.').map(|part| part.parse().ok()).collect::<Option<Vec<u64>>>()?;
    (numbers.len() == 3).then_some((numbers, pre.is_none()))
}

#[cfg(test)]
#[path = "releases_tests.rs"]
mod tests;
