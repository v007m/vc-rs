//! What an agent may do under a profile (D195, D849).

use vc_model::{Access, Effect};

use super::agents_moves;
use super::types;
use super::types::{Shape, Ty};
use super::{Renamed, renamed};

shape! {
    agents = Shape::new("agents", "What an agent may do under a profile", &[
        types::key("run", Ty::Enum(&Access::WORDS)).default("deny").doc("Run tests, within what `call` allows for what they send").example("allow"),
        types::key("write", Ty::Enum(&Access::WORDS)).default("deny").doc("Change api and test files: `allow`, `ask` or `deny`").example("ask"),
        types::key("call", Ty::Obj(call_access)).doc("What an agent's requests may do, by effect; an effect left out is `deny`").example("{read: allow, change: ask}"),
    ])
    .renamed(&[
        renamed("run", Renamed::Value(agents_moves::run), "D849"),
        renamed("writeDefinitions", Renamed::Value(agents_moves::write), "D849"),
        renamed("call", Renamed::Fold(agents_moves::call), "D849"),
        renamed("approve", Renamed::Fold(agents_moves::approve), "D849"),
    ])
}

shape! {
    call_access = Shape::new("callAccess", "What an agent's requests may do, by what they do to the service", &[
        types::key(Effect::Read.key(), Ty::Enum(&Access::WORDS)).default("deny").doc("Requests that change nothing: `GET`, `HEAD`, `OPTIONS`, a GraphQL query").example("allow"),
        types::key(Effect::Change.key(), Ty::Enum(&Access::WORDS)).default("deny").doc("Requests that create or update: `POST`, `PUT`, `PATCH`, a GraphQL mutation, a gRPC call; what is not classified").example("ask"),
        types::key(Effect::Delete.key(), Ty::Enum(&Access::WORDS)).default("deny").doc("Requests that remove: `DELETE`").example("deny"),
    ])
}
