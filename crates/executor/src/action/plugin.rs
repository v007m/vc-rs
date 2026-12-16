//! A plugin type's runtime (D1166): its block, rendered as JSON, posted to
//! `vc-plugin://<plugin>/<type>`, the address the run's transport hands to the plugin.

use http::Uri;
use serde_json::Value;
use vc_model::{Action, ActionId, Api, BodySpec, Exchange, Failure, PluginBody, Protocol, RenderedRequest};

use super::protocol::ProtocolRuntime;
use super::request;
use crate::Render;

/// The scheme of a plugin type's address.
pub const SCHEME: &str = "vc-plugin";

/// Sends a plugin type's block.
#[derive(Debug)]
pub struct PluginRuntime;

impl ProtocolRuntime for PluginRuntime {
    fn protocol(&self) -> Protocol {
        Protocol::Plugin
    }

    fn request(
        &self,
        render: &Render<'_>,
        api: &Api,
        (id, _): (ActionId, &Action),
    ) -> Result<RenderedRequest, Failure> {
        let BodySpec::Plugin(body) = &api.body else {
            return Err(request::rendering("a plugin type's api has no block to send"));
        };
        let sent = RenderedRequest::new(http::Method::POST, address(body)?);
        request::with_body(render, sent, (id, &api.body))
    }

    fn response(&self, exchange: &Exchange) -> Value {
        request::received(exchange)
    }
}

/// `vc-plugin://<plugin>/<type>`.
fn address(body: &PluginBody) -> Result<Uri, Failure> {
    let written = format!("{SCHEME}://{}/{}", body.plugin, body.type_name);
    written.parse().map_err(|_| request::rendering(&format!("`{written}` is not a plugin address")))
}

#[cfg(test)]
#[path = "plugin_tests.rs"]
mod tests;
