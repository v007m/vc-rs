//! `loop` and `tools` (D1350, D1357): a conversation with a model on a `call`, and how vc answers
//! the tools the model calls. Which form a `tools` entry uses, and where `loop` fits, is checked
//! in link (`link/agent_loop.rs`).

use vc_model::LoopLimits;

use super::common;
use super::common::VARS;
use super::types;
use super::types::{Scope, Shape, Ty};

/// The most `loop.max` takes.
const MOST_TURNS: i64 = LoopLimits::MAX_TURNS as i64;

/// The most `loop.user.turns` takes.
const MOST_USER_TURNS: i64 = LoopLimits::USER_TURNS as i64;

/// `loop`: how a call talks with a model.
pub const LOOP: Ty = Ty::Obj(agent_loop);

/// `tools`: how vc answers each tool the model calls, by name. A string, list or `{$file: …}` is
/// shorthand for `{result: …}`.
pub const TOOLS: Ty = Ty::MapOf(&Ty::Either(&[Ty::Obj(tool), Ty::List(&Ty::Value), Ty::Template]));

shape! {
    /// `loop` on a call (D1350).
    agent_loop = Shape::new("agentLoop", "Talk with a model: send, answer its tool calls from `tools`, and send again until it answers", &[
        types::key("max", Ty::Int).default("10").min(1).max(MOST_TURNS)
            .doc("Most calls to the model in this conversation, the first included").example("8"),
        types::key("until", Ty::Obj(common::expect)).scope(Scope::CALL)
            .doc("Checks judged after each model turn; when they hold, the loop stops without running that turn's tools")
            .example("{ai: {text: {$contains: done}}}"),
        types::key("user", Ty::Obj(sim_user))
            .doc("A simulated user: a second api that answers each of the model's final answers")
            .example("{api: users#customer, scenario: 'You want a refund for order 4411.'}"),
    ])
}

shape! {
    /// `loop.user` (D1371): the api that plays the user, who it is, and when it stops.
    sim_user = Shape::new("simUser", "A simulated user that answers the model's final answers", &[
        types::key("api", Ty::Ref).required().doc("The api that plays the user; it reads `${prompt…}` and is asked in its own scope")
            .example("users#customer"),
        types::key("scenario", Ty::Template).required().doc("Who the user is and what they want, rendered in the call's scope")
            .example("You are Sam. You want a refund, not a replacement."),
        types::key("turns", Ty::Int).default("5").min(1).max(MOST_USER_TURNS)
            .doc("Most messages the simulated user writes").example("6"),
        types::key("stop", Ty::Text).default(LoopLimits::DEFAULT_STOP)
            .doc("The word that ends the conversation when the user writes it").example("'###STOP###'"),
    ])
}

shape! {
    /// One `tools` entry (D1357): exactly one of `result`, `results`, `call`, `error` and `$file`;
    /// `call` may have `vars` and `result` beside it.
    tool = Shape::new("tool", "How vc answers one tool the model calls", &[
        types::key("result", Ty::Value).doc("The result on every call: a value, a template over `tool`, or `$file`; beside `call`, rendered over its response")
            .example("{status: shipped, orderId: '${tool.args.orderId}'}"),
        types::key("results", Ty::List(&Ty::Value)).doc("One result per call of this tool, in order; the last repeats")
            .example("[{status: processing}, {status: shipped}]"),
        types::key("call", Ty::Ref).doc("An api of the project to run for the result, with `tool` bound").example("orders#cancel"),
        types::key("vars", VARS).doc("Vars for the `call`").example("{orderId: '${tool.args.orderId}'}"),
        types::key("error", Ty::Template).doc("The model gets an error result with this text").example("order service unavailable"),
        types::key("$file", Ty::Text).doc("Shorthand for `result: {$file: …}`: a JSON or YAML file, read at `vc check`")
            .example("tools/order-4411.json"),
    ])
    .scopes(&[("call", Scope::CALL)])
}
