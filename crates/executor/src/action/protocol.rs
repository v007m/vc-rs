//! The runtime of each api `type` (D342): how a call to an api of that type builds its request
//! and reads its response. No I/O: the pipeline and its transport send the request.

use std::fmt;
use std::sync::Arc;

use serde_json::Value;
use vc_model::{Action, ActionId, Api, Exchange, Failure, PriceTable, Program, Protocol, RenderedRequest};

use super::ai::AiRuntime;
use super::descriptors::DescriptorsAt;
use super::graphql::GraphqlRuntime;
use super::grpc::GrpcRuntime;
use super::jsonrpc::JsonrpcRuntime;
use super::plugin::PluginRuntime;
use super::request;
use super::sse::SseRuntime;
use super::stream::StreamRuntime;
use super::websocket::WebsocketRuntime;
use crate::ai::Pricing;
use crate::{AiAnswer, AiFormat, AiFormats, AiMismatch, Render};

/// How a call to an api of one type is built and read back.
pub trait ProtocolRuntime: fmt::Debug + Send + Sync {
    /// The type this runtime serves.
    fn protocol(&self) -> Protocol;
    /// The request a call to `api` sends.
    fn request(&self, render: &Render<'_>, api: &Api, call: (ActionId, &Action)) -> Result<RenderedRequest, Failure>;
    /// The `response` root a call's checks, saves and later actions read.
    fn response(&self, exchange: &Exchange) -> Value;
    /// The errors `response` (the root [`Self::response`] gave) carries, normalised, which hold
    /// back an api's default `save` and its `cleanup` (D345); none for a type without them.
    ///
    /// # Errors
    ///
    /// A failure when `response` is not one this type answers with.
    fn errors(&self, response: &Value) -> Result<Vec<Value>, Failure> {
        let _ = response;
        Ok(Vec::new())
    }
    /// How this type opens and reads a stream (D421); `None` for a type whose call is one
    /// request and one response.
    fn stream(&self) -> Option<&dyn StreamRuntime> {
        None
    }
    /// The status `exchange` answered with, as `expect.status` and `saveOn` match it: the HTTP
    /// status, or for `grpc` its gRPC code (D824).
    fn status(&self, exchange: &Exchange) -> u16 {
        exchange.response.status.as_u16()
    }
    /// A runtime for calls to `api` that holds what it reads from the run's `descriptors`, as
    /// the server the call goes to has them; `None` for a type that needs none, whose calls this
    /// runtime serves as it is (D825, D1761).
    ///
    /// # Errors
    ///
    /// A failure when `api`'s call cannot be built: for `grpc`, its rpc's descriptors are missing.
    fn bind(&self, descriptors: DescriptorsAt<'_>, api: &Api) -> Result<Option<Bound>, Failure> {
        let _ = (descriptors, api);
        Ok(None)
    }
}

/// A runtime bound to one api (D825).
pub type Bound = Arc<dyn ProtocolRuntime>;

/// `http`: the api's method, URL, headers and body as written; the response as received.
#[derive(Debug)]
pub struct HttpRuntime;

impl ProtocolRuntime for HttpRuntime {
    fn protocol(&self) -> Protocol {
        Protocol::Http
    }

    fn request(&self, render: &Render<'_>, api: &Api, call: (ActionId, &Action)) -> Result<RenderedRequest, Failure> {
        request::rendered(render, api, call)
    }

    fn response(&self, exchange: &Exchange) -> Value {
        request::received(exchange)
    }
}

/// The runtime of every api type, one entry per [`Protocol`], the formats an `ai` api's answer
/// is read in (D1173), and the built-in prices it is costed at (D1176).
#[derive(Clone, Debug)]
pub struct ProtocolRuntimes {
    runtimes: Vec<Arc<dyn ProtocolRuntime>>,
    formats: AiFormats,
    prices: Arc<PriceTable>,
}

impl ProtocolRuntimes {
    /// The runtime of every built-in type.
    #[must_use]
    pub fn standard() -> Self {
        let runtimes: Vec<Arc<dyn ProtocolRuntime>> = vec![
            Arc::new(HttpRuntime),
            Arc::new(GraphqlRuntime),
            Arc::new(SseRuntime),
            Arc::new(WebsocketRuntime),
            Arc::new(GrpcRuntime::default()),
            Arc::new(JsonrpcRuntime),
            Arc::new(PluginRuntime),
        ];
        let prices = Arc::new(PriceTable::vendored().unwrap_or_default());
        Self { runtimes, formats: AiFormats::standard(), prices }
    }

    /// The runtime for calls to `api`, bound to it with `descriptors` (D825, D1761), reading its
    /// answer when it has an `ai` block (D1173), priced by `pricing` (D1176).
    ///
    /// # Errors
    ///
    /// A failure when the registry has no runtime for `api`'s type, or it cannot bind to `api`.
    pub(crate) fn bound(
        &self,
        descriptors: DescriptorsAt<'_>,
        (api, pricing): (&Api, Option<Pricing>),
    ) -> Result<Arc<dyn ProtocolRuntime>, Failure> {
        let missing = || Failure::new(format!("no runtime for {} api", api.protocol.named()));
        let runtime = self.get(api.protocol).ok_or_else(missing)?;
        let bound = runtime.bind(descriptors, api)?.unwrap_or(runtime);
        Ok(AiRuntime::wrapped(bound, api, (&self.formats, pricing)))
    }

    /// How a call to `api` in `program` is priced, its `ai.price` rendered by `render`; `None`
    /// for an api without `ai` (D1176).
    ///
    /// # Errors
    ///
    /// A failure when `ai.price` does not render.
    pub(crate) fn pricing(
        &self,
        render: &Render<'_>,
        (api, program): (&Api, &Arc<Program>),
    ) -> Result<Option<Pricing>, Failure> {
        let Some(spec) = &api.ai else { return Ok(None) };
        let key = spec.price.as_ref().map(|price| render.text(price)).transpose().map_err(request::failed)?;
        Ok(Some(Pricing::new(Arc::clone(&self.prices), Arc::clone(program), key)))
    }

    /// The answer `api`'s `ai` format reads in `response`, a whole answer's root, with the
    /// logprobs and vectors `response.ai` leaves out (D1274); `None` for an api without `ai`.
    pub(crate) fn answer(&self, api: &Api, response: &Value) -> Option<Result<AiAnswer, AiMismatch>> {
        let format = api.ai.as_ref().and_then(|spec| self.formats.format(spec))?;
        Some(format.whole(response.get("body").unwrap_or(&Value::Null)))
    }

    /// The format `api`'s `ai` block names; `None` for an api without one.
    pub(crate) fn format(&self, api: &Api) -> Option<Arc<dyn AiFormat>> {
        api.ai.as_ref().and_then(|spec| self.formats.format(spec))
    }

    /// The runtime for `protocol`, if it has one.
    pub(crate) fn get(&self, protocol: Protocol) -> Option<Arc<dyn ProtocolRuntime>> {
        self.runtimes.iter().find(|runtime| runtime.protocol() == protocol).cloned()
    }

    /// The `response` root a call to `api` gives for `exchange`: what its checks, saves and later
    /// actions see, read with the run's descriptors as the server at their URL has them (D1761),
    /// without an `ai` answer's `cost`, which only the call itself prices (D1176). `None` for a
    /// type without a runtime. The URL is the call's as sent, not `exchange`'s once masked, since
    /// a masked URL names another server (D1767).
    #[must_use]
    pub fn response(&self, (api, descriptors): (&Api, DescriptorsAt<'_>), exchange: &Exchange) -> Option<Value> {
        let runtime = self.get(api.protocol)?;
        let bound = runtime.bind(descriptors, api).ok().flatten().unwrap_or(runtime);
        Some(AiRuntime::wrapped(bound, api, (&self.formats, None)).response(exchange))
    }

    /// The registry with `runtime` serving its type in place of the one there.
    #[cfg(test)]
    #[must_use]
    pub fn with(mut self, runtime: Arc<dyn ProtocolRuntime>) -> Self {
        self.runtimes.retain(|held| held.protocol() != runtime.protocol());
        self.runtimes.push(runtime);
        self
    }

    /// The types it has a runtime for, in registration order.
    #[must_use]
    pub fn protocols(&self) -> Vec<Protocol> {
        self.runtimes.iter().map(|runtime| runtime.protocol()).collect()
    }
}

#[cfg(test)]
#[path = "protocol_tests.rs"]
mod tests;
