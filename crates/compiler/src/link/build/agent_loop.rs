//! `loop` and its `tools` built into an [`AgentLoop`] (D1350, D1357). A looped call answers from
//! its api file's `tools`, then its api's, then its own, each entry replacing the one before by
//! name. A `call:` tool is an action of its own, owned as the looped call is and built before it,
//! as a `cache.verify` is. A `{$file: …}` result is the file the compile was given, as a value.

use indexmap::IndexMap;
use vc_model::{
    AgentLoop, ApiId, LoopLimits, Namespace, Origin, Owner, Part, Reference, SimUser, SourceSpan, Template,
    TemplateValue, Tool, ToolCall, ToolSource,
};
use vc_parser::{Node, Value};

use super::{Build, Built, expect, read, rows};
use crate::link::project::{self, Source};
use crate::link::saves;
use crate::link::tools::is_file;
use crate::schema;

/// The tools a looped call answers with, by name.
pub type Tools = IndexMap<String, Tool>;

impl<'a> Build<'_, 'a> {
    /// The tools of the call at `node`, `call:` tools built as actions; none when it does not loop.
    pub fn tools(&mut self, source: &Source<'a>, node: &Node, owner: Owner) -> Built<Tools> {
        let mut tools = Tools::new();
        if node.get("loop").is_none() {
            return Ok(tools);
        }
        let project = self.project;
        if let Some(item) = saves::called(project, (source, node)) {
            let file = project.source(item);
            self.layer(&mut tools, (file, file.root.get("tools")), owner)?;
            self.layer(&mut tools, (file, item.node.get("tools")), owner)?;
        }
        self.layer(&mut tools, (source, node.get("tools")), owner)?;
        Ok(tools)
    }

    /// Adds the entries of one `tools` map over those before it.
    fn layer(&mut self, tools: &mut Tools, (source, map): (&Source<'a>, Option<&Node>), owner: Owner) -> Built<()> {
        for entry in map.map(Node::entries).unwrap_or_default() {
            let Some(answer) = self.answer(source, &entry.value, owner)? else { continue };
            tools.insert(entry.key.clone(), Tool { source: answer, span: entry.value.span });
        }
        Ok(())
    }

    /// How one entry answers; `None` for an entry link has reported.
    fn answer(&mut self, source: &Source<'a>, node: &Node, owner: Owner) -> Built<Option<ToolSource>> {
        if !matches!(node.value, Value::Map(_)) || is_file(node) {
            return Ok(Some(ToolSource::Result(self.result(source, node))));
        }
        if node.get("call").is_some() {
            return Ok(self.tool_call(source, node, owner)?.map(ToolSource::Call));
        }
        if let Some(result) = node.get("result") {
            return Ok(Some(ToolSource::Result(self.result(source, result))));
        }
        if let Some(results) = node.get("results") {
            return Ok(Some(ToolSource::Results(results.items().iter().map(|one| self.result(source, one)).collect())));
        }
        Ok(node.get("error").and_then(|error| read::template(source, error)).map(ToolSource::Error))
    }

    /// A `call:` tool: its action, and its `result`, `${response.body}` when not written.
    fn tool_call(&mut self, source: &Source<'a>, node: &Node, owner: Owner) -> Built<Option<ToolCall>> {
        let Some(&action) = self.block(source, (std::slice::from_ref(node), owner))?.first() else { return Ok(None) };
        let result = node.get("result").map_or_else(|| response_body(node.span), |result| self.result(source, result));
        Ok(Some(ToolCall { action, result }))
    }

    /// A result as written, or the data of the file a `{$file: …}` names. A compile that was not
    /// given the file (an editor's, with no project files) keeps the map as written.
    fn result(&self, source: &Source<'_>, node: &Node) -> TemplateValue {
        let file = self.data.file_at(source, node).filter(|_| is_file(node));
        file.map_or_else(|| read::setting(source, node), |file| rows::literal(&schema::to_json(file)))
    }

    /// `loop` at `node`, with its `tools` and its simulated `user`; `until` is judged as the
    /// call's own checks are.
    pub fn agent_loop(
        &mut self,
        source: &Source<'_>,
        node: &Node,
        (tools, origin): (Tools, Origin),
    ) -> Built<Option<Box<AgentLoop>>> {
        let Some(written) = node.get("loop") else { return Ok(None) };
        let until = written.get("until").map(|_| expect::until(source, written, origin));
        let max = read::number(written, "max").unwrap_or(LoopLimits::DEFAULT_MAX);
        let user = written.get("user").map(|user| self.sim_user(source, user)).transpose()?.flatten();
        Ok(Some(Box::new(AgentLoop { max, until, tools, user, span: written.span })))
    }

    /// `loop.user` (D1371); `None` when its `api` or `scenario` is not written as link wants,
    /// which link reports.
    fn sim_user(&mut self, source: &Source<'_>, node: &Node) -> Built<Option<SimUser>> {
        let Some(api) = project::text(node, "api").filter(|api| !api.contains("${")) else { return Ok(None) };
        let Some(scenario) = node.get("scenario").and_then(|scenario| read::template(source, scenario)) else {
            return Ok(None);
        };
        let api = ApiId::new(self.sym(&source.resolve(api))?);
        let turns = read::number(node, "turns").unwrap_or(LoopLimits::DEFAULT_USER_TURNS);
        let stop = project::text(node, "stop").unwrap_or(LoopLimits::DEFAULT_STOP).to_owned();
        Ok(Some(SimUser { api, scenario, turns, stop, span: node.span }))
    }
}

/// `${response.body}`, spanning the entry.
fn response_body(span: SourceSpan) -> TemplateValue {
    let path = expect::path("body");
    let reference = Reference {
        ns: Namespace::Response,
        path,
        args: Vec::new(),
        pipes: Vec::new(),
        span,
        root_span: span,
        bare: false,
    };
    TemplateValue::String(Template { parts: vec![Part::Ref(reference)] })
}
