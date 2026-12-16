//! A plugin type's runtime (D1166): its block, rendered as JSON, posted inside the
//! `executor/send` envelope to `vc-plugin://<plugin>/<type>`, the address the run's transport
//! hands to the plugin.

use bytes::Bytes;
use http::header::CONTENT_TYPE;
use http::{HeaderValue, Uri};
use serde_json::{Value, json};
use vc_model::{
    Action, ActionId, Api, BodySpec, Exchange, Failure, PLUGIN_SCHEME, PluginBody, Protocol, RenderedRequest,
};

use super::protocol::ProtocolRuntime;
use super::{call, request};
use crate::Render;

/// Sends a plugin type's block.
#[derive(Debug)]
pub struct PluginRuntime;

impl ProtocolRuntime for PluginRuntime {
    fn protocol(&self) -> Protocol {
        Protocol::Plugin
    }

    /// `{api, type, request, timeoutMs}`: the api's full ID, its type, its rendered block and
    /// the attempt's timeout, which the plugin may use to give up in time.
    fn request(
        &self,
        render: &Render<'_>,
        api: &Api,
        (_, action): (ActionId, &Action),
    ) -> Result<RenderedRequest, Failure> {
        let BodySpec::Plugin(body) = &api.body else {
            return Err(request::rendering("a plugin type's api has no block to send"));
        };
        let program = render.program();
        let timeout = call::timeout(program, api, action);
        let envelope = json!({
            "api": program.str(api.id.sym()).unwrap_or_default(),
            "type": body.type_name,
            "request": render.value(&body.block).map_err(request::failed)?,
            "timeoutMs": u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX),
        });
        let mut sent = RenderedRequest::new(http::Method::POST, address(body)?);
        drop(sent.headers.insert(CONTENT_TYPE, HeaderValue::from_static(request::JSON)));
        sent.body = Bytes::from(envelope.to_string());
        Ok(sent)
    }

    fn response(&self, exchange: &Exchange) -> Value {
        request::received(exchange)
    }
}

/// `vc-plugin://<plugin>/<type>`.
fn address(body: &PluginBody) -> Result<Uri, Failure> {
    let written = format!("{PLUGIN_SCHEME}://{}/{}", body.plugin, body.type_name);
    written.parse().map_err(|_| request::rendering(&format!("`{written}` is not a plugin address")))
}

#[cfg(test)]
#[path = "plugin_tests.rs"]
mod tests;
