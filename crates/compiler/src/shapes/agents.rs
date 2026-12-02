//! What an agent may do under a profile.

use super::common::METHODS;
use super::types;
use super::types::{Shape, Ty};

shape! {
    agents = Shape::new("agents", "What an agent may do under a profile", &[
        types::key("run", Ty::Bool).default("false").doc("Run tests, within `call` and `approve`"),
        types::key("call", Ty::List(&Ty::Enum(METHODS))).default("[]").doc("Methods sent without asking").example("[GET, POST]"),
        types::key("approve", Ty::List(&Ty::Enum(METHODS))).default("[]").doc("Methods sent once a person approves"),
        types::key("writeDefinitions", Ty::Either(&[Ty::Bool, Ty::Enum(&["ask"])])).default("false")
            .doc("Change definition files: `true`, `false` or `ask`"),
    ])
}
