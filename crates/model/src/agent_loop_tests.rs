use super::{LoopLimits, SimUser, Stopped, ToolKind, ToolSource, is_tool_name};
use crate::{Template, TemplateValue};

#[test]
fn each_stop_word_and_tool_kind_reads_back_from_its_key() {
    for stopped in Stopped::ALL {
        assert_eq!(Stopped::from_key(stopped.key()), Some(stopped));
    }
    for kind in ToolKind::ALL {
        assert_eq!(ToolKind::from_key(kind.key()), Some(kind));
    }
    assert_eq!(Stopped::from_key("done"), None);
    assert_eq!(ToolKind::from_key("vars"), None);
}

#[test]
fn a_source_names_its_kind() {
    let literal = TemplateValue::Bool(true);
    assert_eq!(ToolSource::Result(literal.clone()).kind(), ToolKind::Result);
    assert_eq!(ToolSource::Results(vec![literal]).kind(), ToolKind::Results);
    assert_eq!(ToolSource::Error(Template::default()).kind(), ToolKind::Error);
}

#[test]
fn tool_names_follow_the_providers_rule() {
    assert!(is_tool_name("lookupOrder") && is_tool_name("search_policy-2") && is_tool_name(&"a".repeat(64)));
    assert!(!is_tool_name("") && !is_tool_name(&"a".repeat(65)));
    assert!(!is_tool_name("look up") && !is_tool_name("orders.get") && !is_tool_name("café"));
}

#[test]
fn the_limits_hold_the_design_values() {
    assert_eq!((LoopLimits::MAX_TURNS, LoopLimits::DEFAULT_MAX), (100, 10));
    assert_eq!((LoopLimits::CALLS_PER_TURN, LoopLimits::CALLS_PER_LOOP, LoopLimits::TOOLS), (32, 256, 64));
    assert_eq!(LoopLimits::BODY_BYTES, 32 * LoopLimits::RESULT_BYTES);
    assert_eq!((LoopLimits::USER_TURNS, LoopLimits::DEFAULT_USER_TURNS), (50, 5));
    assert_eq!(LoopLimits::DEFAULT_STOP, "###STOP###");
}

#[test]
fn a_simulated_user_stops_on_its_word_anywhere_in_a_trimmed_reply() {
    let user = SimUser {
        api: crate::ApiId::new(crate::StringTable::new().intern("users#customer").unwrap()),
        scenario: Template::default(),
        turns: 5,
        stop: LoopLimits::DEFAULT_STOP.to_owned(),
        span: crate::SourceSpan::new(crate::SourceFileId::new(0), crate::Pos::START, crate::Pos::START),
    };
    assert!(user.stops("###STOP###") && user.stops("  Thanks, bye. ###STOP###\n"));
    assert!(!user.stops("I still want a refund.") && !user.stops("###STO"));
}
