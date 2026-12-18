use serde_json::json;
use vc_model::LoopLimits;
use vc_template::RenderError;

use super::{rendered, unmade};
use crate::machine::{Called, ToolAsk};

fn ask(name: &str) -> ToolAsk {
    ToolAsk { call: Called::new("c1", name, json!({})), turn: 1, index: 1, calls: 1 }
}

#[test]
fn a_missing_tool_argument_is_the_model_s_v5154_and_any_other_render_failure_the_entry_s_v5155() {
    let missing = RenderError::missing("`tool.args.orderId` is missing: `tool.args` is {}");
    let error = rendered(Err(missing), &ask("lookup")).unwrap_err();
    assert_eq!(error.why, "`tool.args.orderId` is missing: `tool.args` is {}", "the model is told what it left out");
    assert_eq!(error.warning.and_then(|warning| warning.code), Some("V5154".to_owned()));
    let unset = RenderError::missing("`var.region` is not set");
    let error = rendered(Err(unset), &ask("lookup")).unwrap_err();
    assert_eq!(error.why, "its result did not render: `var.region` is not set");
    let warning = error.warning.expect("a warning");
    assert_eq!(warning.code.as_deref(), Some("V5155"));
    assert!(warning.message.starts_with("the tool `lookup` gave no result"), "{}", warning.message);
}

#[test]
fn a_result_over_256_kib_is_refused_and_one_at_the_cap_goes() {
    let at_cap = json!("x".repeat(LoopLimits::RESULT_BYTES - 2));
    assert_eq!(rendered(Ok(at_cap.clone()), &ask("big")).ok(), Some(at_cap));
    let over = json!("x".repeat(LoopLimits::RESULT_BYTES));
    let error = rendered(Ok(over), &ask("big")).unwrap_err();
    assert!(error.why.starts_with("its result is 262146 bytes; the most is 262144"), "{}", error.why);
    assert_eq!(error.warning.and_then(|warning| warning.code), Some("V5155".to_owned()));
}

#[test]
fn a_kind_with_no_runner_gives_an_error_result() {
    let error = unmade(&ask("cancel"), "no runner answers `call` tools");
    assert_eq!(error.why, "no runner answers `call` tools");
    let message = error.warning.map(|warning| warning.message).unwrap_or_default();
    assert_eq!(
        message,
        "the tool `cancel` gave no result: no runner answers `call` tools; the model got an error result"
    );
}
