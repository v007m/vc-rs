#![cfg(test)]

use std::time::Duration;

use vc_diagnostics::{Code, Diagnostic};
use vc_model::{
    Namespace, Pos, Reference, ScalarSource, ScalarStyle, SourceFileId, SourceSpan, StatusPattern, StringTable,
};
use vc_template::Roots;

fn span() -> SourceSpan {
    SourceSpan::new(SourceFileId::new(0), Pos::new(4, 9, 50), Pos::new(4, 14, 55))
}

fn reference(text: &str, strings: &mut StringTable) -> Reference {
    let end = Pos::new(1, 1 + u32::try_from(text.len()).unwrap(), text.len());
    let span = SourceSpan::new(SourceFileId::new(0), Pos::START, end);
    vc_template::parse(text, ScalarSource { span, style: ScalarStyle::Plain }, strings)
        .unwrap()
        .single_ref()
        .cloned()
        .unwrap()
}

fn check(roots: &Roots, text: &str) -> Result<(), Box<Diagnostic>> {
    let mut strings = StringTable::new();
    roots.check(&reference(text, &mut strings), &strings)
}

fn code(roots: &Roots, text: &str) -> Code {
    check(roots, text).unwrap_err().code
}

#[test]
fn everyday_roots_are_available_everywhere() {
    for text in ["${var.a}", "${env.HOME}", "${secret.key}", "${fake.uuid}", "${dataset.users}", "${run.id}"] {
        assert!(check(&Roots::new(), text).is_ok(), "{text}");
    }
}

#[test]
fn only_keeps_the_named_roots_whatever_else_is_added() {
    let why = "read before the run";
    let roots = Roots::new().with_call().in_for_each().only(&[Namespace::Var, Namespace::Dataset], why);
    assert!(check(&roots, "${var.a}").is_ok() && check(&roots, "${dataset.users | take(3)}").is_ok());
    for (text, name) in
        [("${fake.uuid}", "fake"), ("${response.body}", "response"), ("${item.n}", "item"), ("${seed.id}", "seed")]
    {
        let diagnostic = *check(&roots, text).unwrap_err();
        assert_eq!((diagnostic.code, diagnostic.message), (Code::V2105, format!("`{name}` is not available here")));
        assert_eq!(diagnostic.help, [why]);
    }
}

#[test]
fn call_roots_need_a_call() {
    let diagnostic = *check(&Roots::new(), "${response.body}").unwrap_err();
    assert_eq!((diagnostic.code, diagnostic.message.as_str()), (Code::V2105, "`response` is not available here"));
    assert_eq!(diagnostic.help, ["`response` is available once a call is made: in expect, save, poll and cleanup"]);
    assert_eq!(code(&Roots::new(), "${request.url}"), Code::V2105);
    assert!(check(&Roots::new().with_call(), "${response.status}").is_ok());
    assert!(check(&Roots::new().with_call(), "${request.url}").is_ok());
}

#[test]
fn a_bare_response_field_is_a_step_id_that_did_not_run() {
    for (roots, fixes) in [(Roots::new(), 0), (Roots::new().with_call(), 1)] {
        let diagnostic = *check(&roots, "${headers.etag}").unwrap_err();
        assert_eq!(diagnostic.code, Code::V2105);
        assert_eq!(diagnostic.message, "`headers` is not available here");
        assert_eq!(diagnostic.fixes.len(), fixes);
    }
    assert!(check(&Roots::new().with_call(), "${response.body}").is_ok());
}

#[test]
fn step_reads_name_the_step_under_the_step_root() {
    let mut strings = StringTable::new();
    let read = reference("${step.original.body.items}", &mut strings);
    let vc_model::Namespace::Step(id) = read.ns else { panic!("expected a step") };
    assert_eq!((strings.resolve(id), read.bare, read.path.segments.len()), (Some("original"), false, 2));
    assert_eq!(read.root_span.byte_range(), 7..15);
    assert!(Roots::new().with_step(id).check(&read, &strings).is_ok());
    let old = reference("${original.body.items}", &mut strings);
    assert!(old.bare);
    assert_eq!(old.ns, read.ns);
}

#[test]
fn a_step_may_be_named_like_a_root_word_or_a_response_field() {
    let mut strings = StringTable::new();
    for name in ["body", "status", "var2"] {
        let read = reference(&format!("${{step.{name}.status}}"), &mut strings);
        let vc_model::Namespace::Step(id) = read.ns else { panic!("expected a step") };
        assert!(Roots::new().with_step(id).check(&read, &strings).is_ok());
    }
}

#[test]
fn loop_roots_outside_their_block_are_v2102() {
    let none = Roots::new();
    assert_eq!(
        (code(&none, "${item}"), code(&none, "${iteration.index}"), code(&none, "${example.x}")),
        (Code::V2102, Code::V2102, Code::V2102)
    );
    let diagnostic = *check(&none, "${item}").unwrap_err();
    assert_eq!(diagnostic.help, ["`item` is available only inside forEach"]);
    assert!(check(&Roots::new().in_for_each(), "${item.id}").is_ok());
    assert!(check(&Roots::new().in_for_each(), "${iteration.index}").is_ok());
    assert!(check(&Roots::new().in_loop(), "${iteration.count}").is_ok());
    assert_eq!(code(&Roots::new().in_loop(), "${item}"), Code::V2102);
    assert!(check(&Roots::new().with_examples(), "${example.email}").is_ok());
    assert_eq!(code(&Roots::new().with_examples(), "${iteration}"), Code::V2102);
}

#[test]
fn step_roots_need_that_step() {
    let mut strings = StringTable::new();
    let place = reference("${place.body.id}", &mut strings);
    let other = reference("${login.body}", &mut strings);
    let vc_model::Namespace::Step(id) = place.ns else { panic!("expected a step") };
    let roots = Roots::new().with_call().with_step(id);
    assert!(roots.check(&place, &strings).is_ok());
    let diagnostic = *roots.check(&other, &strings).unwrap_err();
    assert_eq!((diagnostic.code, diagnostic.message.as_str()), (Code::V2105, "`login` is not available here"));
    assert_eq!(diagnostic.help, ["`login` is available only after that action, in the same test or block"]);
    assert_eq!(diagnostic.primary.span.byte_range(), 0..13);
    let unnamed = roots.check(&other, &StringTable::new()).unwrap_err();
    assert_eq!(unnamed.message, "`step` is not available here");
}

#[test]
fn durations_take_a_unit() {
    let ok = |text| vc_template::parse_duration(text, span()).unwrap().get();
    assert_eq!(ok("250ms"), Duration::from_millis(250));
    assert_eq!(ok("2s"), Duration::from_secs(2));
    assert_eq!(ok("3m"), Duration::from_secs(180));
    assert_eq!(ok("12h"), Duration::from_hours(12));
    assert_eq!(ok("0s"), Duration::ZERO);
    assert_eq!(ok("2d"), Duration::from_hours(48));
}

#[test]
fn durations_may_be_compound() {
    let ok = |text| vc_template::parse_duration(text, span()).unwrap().get();
    assert_eq!(ok("1m30s"), Duration::from_secs(90));
    assert_eq!(ok("1d2h3m4s5ms"), Duration::from_millis(93_784_005));
    for text in ["30s1m", "1m1m", "1m30", "1m 30s", "s30", "1m30x"] {
        let diagnostic = *vc_template::parse_duration(text, span()).unwrap_err();
        assert_eq!((diagnostic.code, diagnostic.fixes.len()), (Code::V2301, 0), "{text}");
    }
}

#[test]
fn a_bare_number_gets_two_suggested_fixes() {
    let diagnostic = *vc_template::parse_duration("500", span()).unwrap_err();
    assert_eq!((diagnostic.code, diagnostic.message.as_str()), (Code::V2301, "invalid duration `500`"));
    let [ms, s] = &diagnostic.fixes[..] else { panic!("expected two fixes") };
    assert!(!ms.certain && !s.certain);
    assert_eq!((ms.edits[0].new_text.as_str(), ms.edits[0].range.clone()), ("500ms", 50..55));
    assert_eq!(s.edits[0].new_text, "500s");
}

#[test]
fn bad_durations_have_no_fix() {
    for text in [
        "99999999999999999999",
        "",
        "ms",
        "2 s",
        "2sec",
        "1.5s",
        "-1s",
        "2S",
        "99999999999999999999h",
        "18446744073709551615h",
    ] {
        let diagnostic = *vc_template::parse_duration(text, span()).unwrap_err();
        assert_eq!((diagnostic.code, diagnostic.fixes.len()), (Code::V2301, 0), "{text}");
        assert_eq!(diagnostic.primary.span, span());
    }
}

#[test]
fn sizes_are_binary() {
    let ok = |text| vc_template::parse_size(text, span()).unwrap().bytes();
    assert_eq!((ok("512b"), ok("4kb"), ok("1mb"), ok("2gb")), (512, 4096, 1_048_576, 2_147_483_648));
    assert_eq!((ok("4kib"), ok("1mib"), ok("2gib")), (4096, 1_048_576, 2_147_483_648));
    for text in ["4", "4k", "4KB", "kb", "4 kb", "18446744073709551615kb", "99999999999999999999", "+4", ""] {
        let diagnostic = *vc_template::parse_size(text, span()).unwrap_err();
        assert_eq!((diagnostic.code, diagnostic.message.clone()), (Code::V2301, format!("invalid size `{text}`")));
        assert_eq!(diagnostic.fixes.len(), usize::from(text == "4"), "only a bare number gets a fix: {text}");
    }
    let diagnostic = *vc_template::parse_size("1024", span()).unwrap_err();
    let [fix] = &diagnostic.fixes[..] else { panic!("expected one fix") };
    assert!(fix.certain);
    assert_eq!((fix.title.as_str(), fix.edits[0].new_text.as_str()), ("Write `1024b`", "1024b"));
}

#[test]
fn rates_are_percentages() {
    let ok = |text| vc_template::parse_rate(text, span()).unwrap();
    let share = |value| serde_json::Number::from_f64(value).unwrap();
    assert_eq!([ok("1%"), ok("0.5%"), ok("100%"), ok("0%")], [share(0.01), share(0.005), share(1.0), share(0.0)]);
    for text in ["101%", "-1%", "1.5", "50", "%", "1 %", "1e-2", "NaN", "inf", "1%%", ""] {
        let diagnostic = *vc_template::parse_rate(text, span()).unwrap_err();
        assert_eq!((diagnostic.code, diagnostic.message.clone()), (Code::V2301, format!("invalid rate `{text}`")));
        assert_eq!(diagnostic.primary.span, span());
        assert!(diagnostic.fixes.is_empty(), "{text}");
    }
}

#[test]
fn a_share_is_a_percentage_with_a_certain_fix() {
    for (text, percent) in [("0.01", "1%"), ("1", "100%"), ("0", "0%"), ("0.005", "0.5%"), ("0.07", "7%")] {
        let diagnostic = *vc_template::parse_rate(text, span()).unwrap_err();
        let [fix] = &diagnostic.fixes[..] else { panic!("expected one fix for {text}") };
        assert!(fix.certain, "{text}");
        assert_eq!((fix.edits[0].new_text.as_str(), fix.edits[0].range.clone()), (percent, 50..55), "{text}");
    }
}

#[test]
fn statuses_are_codes_or_classes() {
    let ok = |text| vc_template::parse_status(text, span()).unwrap();
    assert_eq!(
        (ok("201"), ok("100"), ok("599")),
        (StatusPattern::Code(201), StatusPattern::Code(100), StatusPattern::Code(599))
    );
    assert_eq!(
        (ok("1xx"), ok("2xx"), ok("5xx")),
        (StatusPattern::Class(1), StatusPattern::Class(2), StatusPattern::Class(5))
    );
    for text in ["", "99", "099", "600", "2000", "+20", "+99", "+1xx", "0xx", "6xx", "22xx", "xx", "+xx", "20x", "6XX"]
    {
        let diagnostic = *vc_template::parse_status(text, span()).unwrap_err();
        assert_eq!((diagnostic.code, diagnostic.primary.span), (Code::V2303, span()), "{text}");
        assert!(diagnostic.fixes.is_empty(), "{text}");
    }
}

#[test]
fn an_upper_case_class_gets_a_certain_fix() {
    for (text, fixed) in [("2XX", "2xx"), ("5Xx", "5xx")] {
        let diagnostic = *vc_template::parse_status(text, span()).unwrap_err();
        let [fix] = &diagnostic.fixes[..] else { panic!("expected one fix for {text}") };
        assert!(fix.certain);
        assert_eq!(fix.edits[0].new_text, fixed);
    }
}

#[test]
fn the_step_root_needs_an_id() {
    let span = SourceSpan::new(SourceFileId::new(0), Pos::START, Pos::new(1, 9, 8));
    let source = ScalarSource { span, style: ScalarStyle::Plain };
    let error = vc_template::parse("${step}", source, &mut StringTable::new()).unwrap_err();
    assert!(error.to_string().contains("`step` needs a step ID"), "{error}");
}

#[test]
fn every_response_part_reads_cleanly() {
    let roots = Roots::new().with_call();
    for part in
        ["status", "statusMessage", "headers", "trailers", "body", "timing", "messages", "exchange", "ai", "rate"]
    {
        assert!(check(&roots, &format!("${{response.{part}.x}}")).is_ok(), "{part}");
    }
    assert!(check(&roots, "${response}").is_ok());
}

#[test]
fn an_unknown_response_part_is_v2105_with_the_close_part() {
    let roots = Roots::new().with_call();
    let diagnostic = *check(&roots, "${response.bdy.id}").unwrap_err();
    assert_eq!(
        (diagnostic.code, diagnostic.message.as_str()),
        (Code::V2105, "`response.bdy` is not a part of a response")
    );
    assert_eq!(diagnostic.primary.span.byte_range(), 11..14);
    assert_eq!(diagnostic.primary.span.start.column, 12, "the key's column counts from the reference's");
    assert!(diagnostic.help.iter().any(|help| help.contains("did you mean `body`?")), "{:?}", diagnostic.help);
    let fix = &diagnostic.fixes[0];
    assert!(!fix.certain, "a near part is a suggestion (D952)");
    assert_eq!((fix.edits[0].range.clone(), fix.edits[0].new_text.as_str()), (11..14, "body"));
    let case = *check(&roots, "${response.Body.id}").unwrap_err();
    assert!(case.fixes[0].certain, "a case-only difference is the same word");
}

#[test]
fn a_part_with_no_close_one_lists_them_all_and_a_spaced_read_has_no_fix() {
    let roots = Roots::new().with_call();
    let far = *check(&roots, "${response.nothing}").unwrap_err();
    assert!(far.fixes.is_empty(), "no close part, so no fix");
    assert!(far.help.iter().any(|help| help.contains("statusMessage") && help.contains("exchange")), "{:?}", far.help);
    let spaced = *check(&roots, "${ response.bdy }").unwrap_err();
    assert!(spaced.fixes.is_empty(), "a span that is not exact has no fix: {:?}", spaced.fixes);
}

#[test]
fn response_under_a_step_gets_a_drop_fix() {
    let mut strings = StringTable::new();
    let read = reference("${step.first.response.body.id}", &mut strings);
    let Namespace::Step(id) = read.ns else { panic!("expected a step") };
    let roots = Roots::new().with_step(id);
    let diagnostic = *roots.check(&read, &strings).unwrap_err();
    assert_eq!(diagnostic.code, Code::V2105);
    assert_eq!(diagnostic.message, "`step.first` is the response itself: it has no `response` part");
    let fix = &diagnostic.fixes[0];
    assert!(fix.certain);
    assert_eq!((fix.edits[0].range.clone(), fix.edits[0].new_text.as_str()), (12..21, ""));
    let bad = reference("${step.first.bdy}", &mut strings);
    let diagnostic = *roots.check(&bad, &strings).unwrap_err();
    assert_eq!(diagnostic.message, "`step.first.bdy` is not a part of a response");
    assert_eq!(diagnostic.fixes[0].edits[0].new_text, "body");
    assert!(roots.check(&reference("${step.first.messages[0].data}", &mut strings), &strings).is_ok());
}

#[test]
fn command_reads_its_three_parts_only_after_a_command() {
    let roots = Roots::new().with_command();
    for part in ["exitCode", "stdout", "stderr"] {
        assert!(check(&roots, &format!("${{command.{part}}}")).is_ok(), "{part}");
    }
    let unknown = *check(&roots, "${command.stdOut}").unwrap_err();
    assert_eq!(unknown.message, "`command.stdOut` is not a part of a command's result");
    let outside = *check(&Roots::new().with_call(), "${command.stdout}").unwrap_err();
    assert_eq!(outside.help, ["`command` is available once a command runs: in its expect and save"]);
    assert_eq!(code(&roots, "${response.body}"), Code::V2105);
}

#[test]
fn field_is_offered_only_in_a_redact_rule() {
    let mut strings = StringTable::new();
    let read = reference("${nope.x}", &mut strings);
    let diagnostic = Roots::undeclared(&read, "nope", &[]);
    assert!(diagnostic.help.iter().all(|help| !help.contains("field")), "{:?}", diagnostic.help);
    let [help] = diagnostic.help.as_slice() else { panic!("one help, no near root: {:?}", diagnostic.help) };
    assert!(help.starts_with("start it with a root (var, env, secret, response, request, "), "{help}");
    assert!(help.ends_with(", step); `step.<id>` reads the action that ran earlier with that ID"), "{help}");
    assert!(diagnostic.fixes.is_empty(), "{:?}", diagnostic.fixes);
    assert!(check(&Roots::new().in_redact_rule(), "${field}").is_ok());
}

#[test]
fn a_wrong_step_id_lists_only_step_ids() {
    let mut strings = StringTable::new();
    let read = reference("${step.nope.body}", &mut strings);
    let diagnostic = Roots::undeclared(&read, "nope", &["first", "second"]);
    assert_eq!(diagnostic.message, "`step.nope` is not the ID of a step");
    assert!(diagnostic.help.iter().all(|help| !help.contains("var, env")), "{:?}", diagnostic.help);
    assert!(diagnostic.help.iter().chain(&diagnostic.notes).any(|text| text.contains("first, second")));
    assert_eq!(diagnostic.help, ["`step.<id>` reads the action that ran earlier with that ID"]);
    let none = Roots::undeclared(&read, "nope", &[]);
    let no_action = "no action with an `id` ran earlier in this test or block; `step.<id>` reads one that did";
    assert_eq!(none.help, [no_action], "a step ID is never offered the `step` root");
    assert!(none.fixes.is_empty(), "{:?}", none.fixes);
}

#[test]
fn several_near_step_ids_are_all_offered_without_a_fix() {
    let mut strings = StringTable::new();
    let read = reference("${step.user.body}", &mut strings);
    let diagnostic = Roots::undeclared(&read, "user", &["users", "uses", "orders"]);
    assert_eq!(diagnostic.help.last().map(String::as_str), Some("did you mean one of `users`, `uses`?"));
    assert!(diagnostic.fixes.is_empty(), "{:?}", diagnostic.fixes);
}

#[test]
fn the_step_root_in_another_case_gets_a_certain_fix() {
    let mut strings = StringTable::new();
    let read = reference("${Step.make.body.id}", &mut strings);
    let diagnostic = Roots::undeclared(&read, "Step", &["make"]);
    assert!(diagnostic.help.iter().any(|help| help == "did you mean `step`?"), "{:?}", diagnostic.help);
    let [fix] = diagnostic.fixes.as_slice() else { panic!("{:?}", diagnostic.fixes) };
    assert!(fix.certain && fix.title == "Write `step`", "{fix:?}");
    assert_eq!((fix.edits[0].range.clone(), fix.edits[0].new_text.as_str()), (2..6, "step"));
}

#[test]
fn an_unknown_part_keeps_its_fix_before_a_pipe() {
    let mut strings = StringTable::new();
    let read = reference("${step.first.Body.id | upper}", &mut strings);
    let Namespace::Step(id) = read.ns else { panic!("expected a step") };
    let diagnostic = *Roots::new().with_step(id).check(&read, &strings).unwrap_err();
    let [fix] = diagnostic.fixes.as_slice() else { panic!("{:?}", diagnostic.fixes) };
    assert!(fix.certain && fix.title == "Write `body`", "{fix:?}");
    assert_eq!((fix.edits[0].range.clone(), fix.edits[0].new_text.as_str()), (13..17, "body"));
    let tight = reference("${step.first.Body.id|upper}", &mut strings);
    let diagnostic = *Roots::new().with_step(id).check(&tight, &strings).unwrap_err();
    assert_eq!(diagnostic.fixes[0].edits[0].range, 13..17);
}

#[test]
fn a_root_part_keeps_its_fix_before_a_pipe_unless_the_pipe_is_spaced_wide() {
    let roots = Roots::new().with_call();
    let diagnostic = *check(&roots, "${response.Body | upper}").unwrap_err();
    let [fix] = diagnostic.fixes.as_slice() else { panic!("{:?}", diagnostic.fixes) };
    assert!(fix.certain && fix.title == "Write `body`", "{fix:?}");
    assert_eq!(fix.edits[0].range, 11..15);
    let wide = *check(&roots, "${response.Body  |  upper}").unwrap_err();
    assert!(wide.fixes.is_empty(), "the key's bytes are not certain: {:?}", wide.fixes);
}

#[test]
fn the_tool_root_is_read_only_inside_a_tools_entry() {
    let diagnostic = *check(&Roots::new().with_call(), "${tool.args.orderId}").unwrap_err();
    assert_eq!(diagnostic.code, Code::V2105);
    assert_eq!(diagnostic.help, ["`tool` is available only inside a `tools` entry, about the call it answers"]);
    let inside = Roots::new().in_tool();
    for text in ["${tool.name}", "${tool.id}", "${tool.args.orderId}", "${tool.turn}", "${tool.index}", "${tool.calls}"]
    {
        assert!(check(&inside, text).is_ok(), "{text}");
    }
    let mut strings = StringTable::new();
    let wrong = reference("${tool.argz}", &mut strings);
    let unknown = Roots::unknown_part(&wrong, &strings).map(|found| found.code);
    assert_eq!(unknown, Some(Code::V2105), "`argz` is not a part of `tool`");
}
