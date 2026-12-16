//! The compile rules of an api of a type a plugin adds (D1163): it is sent to its plugin as the
//! block named after its type, its file's block of that name merged under its own, key by key.
//! The plugin owns the transport, so the api has no `path` and its method is always `POST`.

use indexmap::IndexMap;
use vc_model::{BodySpec, Method, PluginBody, Protocol, Template, TemplateValue};
use vc_parser::Node;

use super::protocol::ProtocolRules;
use super::read;
use crate::PluginTypes;
use crate::link::data::Data;
use crate::link::project::{self, Source};

/// A plugin type's rules, with the plugin that adds each type (D1165).
#[derive(Default)]
pub struct PluginRules {
    /// Each type a plugin adds, and that plugin's ID.
    owners: IndexMap<String, String>,
}

impl PluginRules {
    /// The rules of the types `plugin_types` adds.
    pub fn owning(plugin_types: &PluginTypes) -> Self {
        Self { owners: plugin_types.iter().map(|(name, added)| (name.clone(), added.plugin.clone())).collect() }
    }
}

impl ProtocolRules for PluginRules {
    fn protocol(&self) -> Protocol {
        Protocol::Plugin
    }

    fn method(&self, _: &Node) -> Method {
        Method::Post
    }

    fn body(&self, (source, _): (&Source<'_>, &Data<'_>), api: &Node) -> BodySpec {
        let Some((type_name, block)) = block(source, api) else { return BodySpec::None };
        let Some(plugin) = self.owners.get(type_name) else { return BodySpec::None };
        BodySpec::Plugin(PluginBody { plugin: plugin.clone(), type_name: type_name.to_owned(), block })
    }

    /// None of its own: the plugin is told the api and its type instead.
    fn path(&self, _: &Source<'_>, _: &Node) -> Option<Template> {
        Some(Template { parts: Vec::new() })
    }
}

/// The api's type and the block it sends: the file's block of that name with the api's own
/// keys over it, or the one of the two that is written; an empty map when neither is.
pub fn block<'n>(source: &Source<'n>, api: &'n Node) -> Option<(&'n str, TemplateValue)> {
    let type_name = project::text(api, "type").or_else(|| project::text(source.root, "type"))?;
    let read = |node: &Node| node.get(type_name).and_then(|block| read::value(source, block));
    let block = match (read(source.root), read(api)) {
        (Some(TemplateValue::Map(mut filed)), Some(TemplateValue::Map(own))) => {
            filed.extend(own);
            TemplateValue::Map(filed)
        }
        (filed, own) => own.or(filed).unwrap_or_else(|| TemplateValue::Map(IndexMap::new())),
    };
    Some((type_name, block))
}

#[cfg(test)]
#[path = "plugin_tests.rs"]
mod tests;
