use vc_diagnostics::{Code, Diagnostics, Severity};
use vc_model::{FileKind, Matcher, MatcherArg, ScalarStyle, SourceFileId, StatusPattern, StringTable, TemplateValue};

use super::{Piece, Tools};
use crate::stage::FileUnit;

fn unit(kind: FileKind, text: &str) -> FileUnit {
    let path = match kind {
        FileKind::Config => "vibranium.config.yaml",
        FileKind::Api => "services/users/users.api.yaml",
        FileKind::Test => "services/users/crud.test.yaml",
        FileKind::Load => "load/peak.load.yaml",
    };
    let path = vc_model::SourcePath::new(path).unwrap();
    let file = vc_model::SourceFile { path, text: text.to_owned(), hash: vc_model::ContentHash::new([0; 32]) };
    crate::stage::unit(SourceFileId::new(0), &file, (&Tools::new(), &mut StringTable::new()))
}

fn codes(diagnostics: &Diagnostics) -> Vec<Code> {
    diagnostics.iter().map(|d| d.code).collect()
}

fn pieces(unit: &FileUnit) -> Vec<&Piece> {
    unit.parts.values().collect()
}

fn test(body: &str) -> String {
    format!("tests:\n  - id: getsUser\n    call: users#get\n{body}")
}

#[test]
fn compiles_templates_and_checks_their_roots() {
    let ok = unit(FileKind::Api, "baseUrl: ${var.url | trim}\n");
    assert!(ok.diagnostics.is_empty(), "{:?}", ok.diagnostics);
    assert!(matches!(pieces(&ok)[..], [Piece::Template(_)]));
    let response = unit(FileKind::Api, "baseUrl: ${response.body}\n");
    assert_eq!(codes(&response.diagnostics), [Code::V2105]);
    let pipe = unit(FileKind::Api, "baseUrl: ${var.url | nope}\n");
    assert_eq!(codes(&pipe.diagnostics).len(), 1);
}

#[test]
fn leaves_step_roots_to_the_linker() {
    for read in ["${step.login.body.token}", "${login.body.token}", "${body.token}"] {
        let step = unit(FileKind::Test, &test(&format!("    vars: {{a: '{read}'}}\n")));
        assert!(step.diagnostics.is_empty(), "{read}: {:?}", step.diagnostics);
    }
}

#[test]
fn a_bare_reply_part_drops_its_template_so_the_linker_does_not_report_it_again() {
    let bare = unit_with("    save: {userId: '${body.id}', name: '${var.name}'}\n");
    assert_eq!(codes(&bare.diagnostics), [Code::V2105]);
    assert_eq!(pieces(&bare).len(), 1, "only `name` is kept: {:?}", pieces(&bare));
    let full = unit_with("    save: {userId: '${response.body.id}', name: '${var.name}'}\n");
    assert!(full.diagnostics.is_empty(), "{:?}", full.diagnostics);
    assert!(matches!(pieces(&full)[..], [Piece::Value(_), Piece::Value(_)]), "{:?}", pieces(&full));
}

#[test]
fn reads_units_and_statuses() {
    let text = test("    timeout: 2s\n    expect:\n      status: [200, 2xx]\n      body: {size: {$lt: 10kb}}\n");
    let unit = unit(FileKind::Test, &text);
    assert!(unit.diagnostics.is_empty(), "{:?}", unit.diagnostics);
    let found = pieces(&unit);
    assert!(matches!(found[0], Piece::Duration(_)));
    let Piece::Matcher(Matcher::Status(statuses)) = found[1] else { panic!("{:?}", found[1]) };
    assert_eq!(statuses, &[StatusPattern::Code(200), StatusPattern::Class(2)]);
    let Piece::Matcher(Matcher::All(calls)) = found[2] else { panic!("{:?}", found[2]) };
    assert!(matches!(calls[0].arg, MatcherArg::Size(_)));
    let bad = unit_with("    timeout: soon\n    expect: {status: 99x}\n");
    assert_eq!(codes(&bad.diagnostics).len(), 2);
    let templated = unit_with("    timeout: ${var.wait}\n");
    assert_eq!(codes(&templated.diagnostics), [Code::V2301]);
    assert!(templated.parts.is_empty());
}

fn unit_with(body: &str) -> FileUnit {
    unit(FileKind::Test, &test(body))
}

/// The help of each V2301 in `text`, one per template it holds.
fn unit_helps(kind: FileKind, text: &str) -> Vec<String> {
    let unit = unit(kind, text);
    let templated: Vec<_> = unit.diagnostics.iter().filter(|found| found.code == Code::V2301).collect();
    assert_eq!(templated.len(), text.matches("${").count(), "{:?}", unit.diagnostics);
    templated.into_iter().flat_map(|found| found.help.clone()).collect()
}

fn steps(step: &str) -> String {
    format!("tests:\n  - id: getsUser\n    steps:\n      - {step}\n        timeout: ${{var.wait}}\n")
}

#[test]
fn names_the_default_timeout_only_for_a_request_timeout() {
    let requests = [
        unit_helps(FileKind::Config, "defaults:\n  timeout: ${var.wait}\n"),
        unit_helps(FileKind::Api, "apis:\n  - id: get\n    path: /users\n    timeout: ${var.wait}\n"),
        unit_helps(FileKind::Test, &steps("call: users#get")),
        unit_helps(
            FileKind::Test,
            &test("    before:\n      - id: seeds\n        call: users#get\n        timeout: ${var.wait}\n"),
        ),
    ];
    for help in requests.iter().flatten() {
        assert!(help.contains("--set defaults.timeout=10s"), "{help}");
        assert!(help.contains("`VC_DEFAULTS_TIMEOUT`") && !help.contains("VIB_"), "{help}");
    }
    let others = [
        unit_helps(FileKind::Test, &test("    timeout: ${var.wait}\n")),
        unit_helps(FileKind::Test, &steps("test: users.crud#makesUser")),
        unit_helps(FileKind::Test, &steps("function: hooks/seed.ts#seedDb")),
        unit_helps(FileKind::Test, &steps("command: make seed")),
        unit_helps(
            FileKind::Test,
            &test("    poll:\n      until: {status: 200}\n      every: ${var.wait}\n      timeout: ${var.wait}\n"),
        ),
        unit_helps(FileKind::Test, &test("    retry:\n      max: 2\n      delay: ${var.wait}\n")),
    ];
    for help in others.iter().flatten() {
        assert_eq!(help, "write it out, such as `2s`");
    }
}

#[test]
fn a_templated_status_is_read_as_a_status_at_run_time() {
    let rows = "    examples:\n      - {status: 415}\n";
    let templated = unit_with(&format!("{rows}    expect:\n      status: ${{example.status}}\n"));
    assert!(templated.diagnostics.is_empty(), "{:?}", templated.diagnostics);
    assert!(matches!(pieces(&templated)[..], [.., Piece::Matcher(Matcher::StatusOf(TemplateValue::String(_)))]));
    let save_on = unit(FileKind::Api, "apis:\n  - id: get\n    path: /a\n    saveOn: ${var.okStatus}\n");
    assert!(save_on.diagnostics.is_empty(), "{:?}", save_on.diagnostics);
    assert!(pieces(&save_on).iter().any(|piece| matches!(piece, Piece::Matcher(Matcher::StatusOf(_)))));
    let unknown = unit_with(&format!("{rows}    expect:\n      status: ${{item.status}}\n"));
    assert_eq!(codes(&unknown.diagnostics), [Code::V2102]);
}

#[test]
fn checks_matcher_arguments() {
    let ok = unit_with(
        "    expect:\n      body:\n        match:\n          id: {$type: string, $length: {$gt: 3}}\n          tags: {$every: {$in: [a, b]}}\n          n: {$between: [1, 5], $not: {$eq: 3}}\n          s: {$regex: '^a+$', $anyOf: [x, {$startsWith: y}]}\n",
    );
    assert!(ok.diagnostics.is_empty(), "{:?}", ok.diagnostics);
    assert_eq!(ok.parts.len(), 4);
    let bad = unit_with(
        "    expect:\n      body:\n        match:\n          a: {$type: strng}\n          b: {$between: [1]}\n          c: {$regex: '(' }\n          d: {$exists: maybe}\n          e: {$in: x}\n          f: {$length: long}\n          g: {$allOf: x}\n",
    );
    assert_eq!(codes(&bad.diagnostics), [Code::V2306; 7]);
    assert_eq!(bad.diagnostics.iter().next().unwrap().help, ["did you mean `string`?"]);
    let unknown = unit_with("    expect:\n      headers: {x-id: {$eq: 1, $lenth: 2}}\n");
    assert_eq!(codes(&unknown.diagnostics), [Code::V1004]);
    let found = unknown.diagnostics.iter().next().unwrap();
    assert_eq!(found.help, ["did you mean `$length`?"]);
    assert!(!found.fixes[0].certain, "a near matcher name is a suggestion (D952): {:?}", found.fixes);
}

#[test]
fn type_takes_int_and_bool_with_a_suggested_fix_to_the_full_word() {
    let spelt =
        unit_with("    expect:\n      body:\n        match:\n          a: {$type: int}\n          b: {$type: bool}\n");
    assert_eq!(codes(&spelt.diagnostics), [Code::V2306; 2]);
    let texts: Vec<_> = spelt.diagnostics.iter().map(|found| found.fixes[0].edits[0].new_text.as_str()).collect();
    assert_eq!(texts, ["integer", "boolean"]);
    assert!(spelt.diagnostics.iter().all(|found| !found.fixes[0].certain), "an alias is a suggestion (D952)");
}

#[test]
fn a_bare_null_type_is_quoted_by_a_certain_fix() {
    let bare = unit_with("    expect:\n      body:\n        match:\n          a: {$type: null}\n");
    let found = bare.diagnostics.iter().next().unwrap();
    assert_eq!(found.code, Code::V2306);
    assert!(found.message.starts_with("`$type` needs one of `string`, "), "{}", found.message);
    assert_eq!(found.help, ["YAML reads a bare `null` as no value; quote it"]);
    assert_eq!((found.fixes[0].title.as_str(), found.fixes[0].certain), ("Write `\"null\"`", true));
    assert_eq!(found.fixes[0].edits[0].new_text, "\"null\"");
}

#[test]
fn plain_keys_are_a_literal_object_even_when_named_like_a_matcher() {
    let literal = unit_with(
        "    expect:\n      body:\n        match:\n          payment: {type: card, last4: \"4242\"}\n          user: {id: 5}\n          size: {LENGTH: 3}\n          note: {startWith: A}\n",
    );
    assert!(literal.diagnostics.is_empty(), "{:?}", literal.diagnostics);
    assert!(pieces(&literal).iter().all(|piece| matches!(piece, Piece::Matcher(Matcher::Equals(_)))));
    let escaped = unit_with("    expect:\n      body:\n        match:\n          shape: {$eq: {type: string}}\n");
    assert!(escaped.diagnostics.is_empty(), "{:?}", escaped.diagnostics);
    assert!(matches!(pieces(&escaped)[..], [Piece::Matcher(Matcher::All(_))]));
}

#[test]
fn matchers_beside_plain_keys_are_v2216() {
    let mixed = unit_with("    expect:\n      body:\n        match:\n          user: {$gt: 1, name: x}\n");
    let [found] = &mixed.diagnostics.iter().collect::<Vec<_>>()[..] else { panic!("{:?}", mixed.diagnostics) };
    assert_eq!((found.code, found.severity), (Code::V2216, Severity::Error));
    assert_eq!(found.fixes.len(), 0);
    let status = unit_with("    expect:\n      status: {$in: [200], x: 1}\n");
    assert_eq!(codes(&status.diagnostics), [Code::V2216]);
}

#[test]
fn a_bare_matcher_map_keeps_its_meaning_with_a_certain_v1019() {
    let old = unit_with(
        "    expect:\n      body:\n        match:\n          n: {gt: 1, lt: 5}\n          t: {type: string}\n",
    );
    assert_eq!(codes(&old.diagnostics), [Code::V1019; 2]);
    assert!(pieces(&old).iter().all(|piece| matches!(piece, Piece::Matcher(Matcher::All(_)))));
    let first = old.diagnostics.iter().next().unwrap();
    assert_eq!(first.fixes[0].edits.iter().map(|edit| edit.new_text.as_str()).collect::<Vec<_>>(), ["$gt", "$lt"]);
    assert!(first.fixes[0].certain);
    let nested = unit_with("    expect:\n      body:\n        match:\n          n: {not: {gt: 1}}\n");
    assert_eq!(codes(&nested.diagnostics), [Code::V1019; 2]);
    let status = unit_with("    expect:\n      status: {in: [200, 201]}\n");
    assert_eq!(codes(&status.diagnostics), [Code::V1019]);
    let timing = unit_with("    expect:\n      timing:\n        total: {lt: 500ms}\n");
    assert_eq!(codes(&timing.diagnostics), [Code::V1019]);
}

#[test]
fn a_status_map_takes_only_matchers_and_a_status_map_or_list_at_least_one() {
    let status = unit_with("    expect:\n      status: {oneOf: [200, 201]}\n");
    assert_eq!(codes(&status.diagnostics), [Code::V1004]);
    let near = unit_with("    expect:\n      status: {Length: 3}\n");
    assert_eq!(codes(&near.diagnostics), [Code::V1004]);
    let dollar = unit_with("    expect:\n      status: {$in: [200, 201]}\n");
    assert!(dollar.diagnostics.is_empty(), "{:?}", dollar.diagnostics);
    let empty = unit_with("    expect:\n      status: {}\n");
    let [found] = &empty.diagnostics.iter().collect::<Vec<_>>()[..] else { panic!("{:?}", empty.diagnostics) };
    assert_eq!((found.code, found.message.as_str()), (Code::V2303, "a status map needs at least one matcher"));
    let save_on = unit(FileKind::Api, "apis:\n  - id: get\n    path: /a\n    saveOn: {}\n");
    assert_eq!(codes(&save_on.diagnostics), [Code::V2303]);
    let none = unit_with("    expect:\n      status: []\n");
    let [found] = &none.diagnostics.iter().collect::<Vec<_>>()[..] else { panic!("{:?}", none.diagnostics) };
    assert_eq!((found.code, found.message.as_str()), (Code::V2303, "a status list needs at least one code or class"));
    let save_on = unit(FileKind::Api, "apis:\n  - id: get\n    path: /a\n    saveOn: []\n");
    assert_eq!(codes(&save_on.diagnostics), [Code::V2303]);
}

#[test]
fn a_scalar_matcher_on_a_list_path_is_v2306_and_list_matchers_pass() {
    let scalar = unit_with("    expect:\n      body:\n        match:\n          items[*].price: {$gt: 0}\n");
    let [found] = &scalar.diagnostics.iter().collect::<Vec<_>>()[..] else { panic!("{:?}", scalar.diagnostics) };
    assert_eq!(found.code, Code::V2306);
    assert_eq!(found.message, "`$gt` compares one value, but `items[*].price` is a list");
    assert!(found.help[0].contains("`$every:`"), "{:?}", found.help);
    let nested = unit_with(
        "    expect:\n      body:\n        match:\n          a[*]: {$not: {$startsWith: x}}\n          b[*].c: {$anyOf: [{$regex: x}, {$length: 2}]}\n",
    );
    assert_eq!(codes(&nested.diagnostics), [Code::V2306, Code::V2306]);
    let words = unit_with(
        "    expect:\n      body:\n        match:\n          items[*].status: {$notIn: [deleted]}\n          a[*]: {$in: [x]}\n          b[*]: {$type: string}\n",
    );
    assert_eq!(codes(&words.diagnostics), [Code::V2306; 3]);
    assert!(words.diagnostics.iter().next().unwrap().message.starts_with("`$notIn` compares one value"));
    let list = unit_with(
        "    expect:\n      body:\n        match:\n          items[*].price: {$every: {$gt: 0}, $length: {$gt: 1}, $contains: 3}\n          items[0].price: {$gt: 0}\n          tags[*]: [a, b]\n",
    );
    assert!(list.diagnostics.is_empty(), "{:?}", list.diagnostics);
}

#[test]
fn reads_ranges_and_lengths_in_their_unit() {
    let timing = unit_with("    expect:\n      timing: {total: {$between: [1s, 2s]}}\n");
    assert!(timing.diagnostics.is_empty(), "{:?}", timing.diagnostics);
    let Piece::Matcher(Matcher::All(calls)) = pieces(&timing)[0] else { panic!("{:?}", pieces(&timing)) };
    let MatcherArg::Range(bounds) = &calls[0].arg else { panic!("{:?}", calls[0].arg) };
    assert!(matches!(bounds.as_ref(), [MatcherArg::Duration(_), MatcherArg::Duration(_)]), "{bounds:?}");
    let lengths = unit_with(
        "    expect:\n      body:\n        match:\n          a: {$length: 3}\n          b: {$length: '${var.n}'}\n",
    );
    assert!(lengths.diagnostics.is_empty(), "{:?}", lengths.diagnostics);
    assert_eq!(lengths.parts.len(), 2);
}

#[test]
fn a_literal_or_eq_under_a_unit_is_read_in_that_unit() {
    let sized = unit_with("    expect:\n      body: {size: 32b}\n      timing: {total: {$eq: 2s}, dns: {$ne: 1ms}}\n");
    assert!(sized.diagnostics.is_empty(), "{:?}", sized.diagnostics);
    let args: Vec<&MatcherArg> = pieces(&sized)
        .into_iter()
        .map(|piece| match piece {
            Piece::Matcher(Matcher::All(calls)) => &calls[0].arg,
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(matches!(args[..], [MatcherArg::Size(_), MatcherArg::Duration(_), MatcherArg::Duration(_)]), "{args:?}");
    let plain = unit_with("    expect:\n      body:\n        match:\n          a: 32b\n          b: {$eq: 2s}\n");
    assert!(plain.diagnostics.is_empty(), "{:?}", plain.diagnostics);
    let Piece::Matcher(Matcher::All(calls)) = pieces(&plain)[1] else { panic!("{:?}", pieces(&plain)) };
    assert!(matches!(pieces(&plain)[0], Piece::Matcher(Matcher::Equals(_))));
    assert!(matches!(calls[0].arg, MatcherArg::Value(_)), "{:?}", calls[0].arg);
    let wrong = unit_with("    expect:\n      body: {size: lots}\n");
    assert_eq!(codes(&wrong.diagnostics), [Code::V2301]);
}

#[test]
fn a_bare_zero_is_zero_in_any_unit_and_other_bare_numbers_get_a_fix() {
    let zero = unit_with(
        "    expect:\n      body: {size: {$ne: 0}}\n      timing: {connect: {$eq: 0}, dns: {$ne: 0}, tls: 0}\n",
    );
    assert!(zero.diagnostics.is_empty(), "{:?}", zero.diagnostics);
    let args: Vec<&MatcherArg> = pieces(&zero)
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Matcher(Matcher::All(calls)) => Some(&calls[0].arg),
            _ => None,
        })
        .collect();
    assert!(matches!(args[0], MatcherArg::Size(size) if size.bytes() == 0), "{args:?}");
    assert!(args[1..].iter().all(|arg| matches!(arg, MatcherArg::Duration(wait) if wait.get().is_zero())), "{args:?}");
    let quoted = unit_with("    expect:\n      body: {size: {$ne: '0'}}\n      timing: {total: {$gt: '0'}}\n");
    assert!(quoted.diagnostics.is_empty(), "a quoted 0 is zero too: {:?}", quoted.diagnostics);
    let bare = unit_with("    expect:\n      body: {size: 1024}\n      timing: {total: {$lt: 5}}\n");
    let fixes: Vec<&str> = bare.diagnostics.iter().flat_map(|d| &d.fixes).map(|fix| fix.title.as_str()).collect();
    assert_eq!(codes(&bare.diagnostics), [Code::V2301, Code::V2301]);
    assert_eq!(fixes, ["Write `1024b`", "Write `5ms`", "Write `5s`"]);
}

#[test]
fn checks_cel_with_the_files_action_ids() {
    let text = "beforeAll:\n  - id: seed\n    command: ./seed\ntests:\n  - id: a\n    call: users#get\n    vars: {n: {$cel: 'seed.body.count + 1'}}\n    expect:\n      cel: {big: response.body.n > 1}\n";
    let unit = unit(FileKind::Test, text);
    assert!(unit.diagnostics.is_empty(), "{:?}", unit.diagnostics);
    let found = pieces(&unit);
    assert!(matches!(found[0], Piece::Template(_)), "the command");
    assert!(matches!(found[1], Piece::Value(TemplateValue::Cel(_))), "{:?}", found[1]);
    assert!(matches!(found[2], Piece::Cel(_)));
    let unknown = unit_with("    vars: {n: {$cel: 'other.count'}}\n");
    assert_eq!(codes(&unknown.diagnostics), [Code::V2105]);
}

#[test]
fn lowers_values_with_their_types() {
    let unit = unit_with("    body: {a: 1, b: 2.5, c: true, d: null, e: [x], f: '0x10'}\n");
    let Piece::Value(TemplateValue::Map(body)) = pieces(&unit)[0] else { panic!() };
    assert_eq!(body["a"], TemplateValue::Number(1.into()));
    assert_eq!(body["c"], TemplateValue::Bool(true));
    assert_eq!(body["d"], TemplateValue::Null);
    assert!(matches!(body["e"], TemplateValue::List(_)));
    assert!(matches!(body["f"], TemplateValue::String(_)));
}

#[test]
fn lowers_an_extended_map_to_its_base_changes_and_removed_paths() {
    let unit = unit_with("    body: {$extend: '${var.order}', city: Pune, $remove: [id, shipping.geo]}\n");
    assert!(unit.diagnostics.is_empty(), "{:?}", unit.diagnostics);
    let Piece::Value(TemplateValue::Extend { changes, remove, .. }) = pieces(&unit)[0] else { panic!() };
    let TemplateValue::Map(changes) = changes.as_ref() else { panic!("{changes:?}") };
    assert_eq!(changes.keys().collect::<Vec<_>>(), ["city"]);
    assert_eq!(remove.iter().map(|path| path.segments.len()).collect::<Vec<_>>(), [1, 2]);
    let bad = unit_with("    body: {$extend: '${var.order}', $remove: id}\n");
    assert_eq!(codes(&bad.diagnostics), [Code::V2302]);
}

#[test]
fn an_extend_base_must_be_a_template_and_remove_needs_extend() {
    for base in ["5", "plain", "[a]", "{a: 1}", "null"] {
        let unit = unit_with(&format!("    body: {{$extend: {base}, a: 1}}\n"));
        assert_eq!(codes(&unit.diagnostics), [Code::V2302], "{base}");
        assert!(
            unit.diagnostics
                .iter()
                .next()
                .is_some_and(|first| first.message.starts_with("expected a template that renders an object, found "))
        );
    }
    let lone = unit_with("    body: {$remove: [name], a: 1}\n");
    assert_eq!(codes(&lone.diagnostics), [Code::V2211]);
    assert_eq!(
        lone.diagnostics.iter().map(|found| found.message.as_str()).collect::<Vec<_>>(),
        ["`$remove` in a map without `$extend`"]
    );
}

#[test]
fn maps_scalar_styles_for_exact_spans() {
    use vc_parser::ScalarStyle as Parsed;
    assert_eq!(super::style(Parsed::Plain, "a"), ScalarStyle::Plain);
    assert_eq!(super::style(Parsed::SingleQuoted, "'it''s'"), ScalarStyle::SingleQuoted { escaped: true });
    assert_eq!(super::style(Parsed::SingleQuoted, "''"), ScalarStyle::SingleQuoted { escaped: false });
    assert_eq!(super::style(Parsed::DoubleQuoted, "\"a\\n\""), ScalarStyle::DoubleQuoted { escaped: true });
    assert_eq!(super::style(Parsed::DoubleQuoted, "\"a\""), ScalarStyle::DoubleQuoted { escaped: false });
    assert_eq!(super::style(Parsed::Literal, "|\n a"), ScalarStyle::Block);
    assert_eq!(super::style(Parsed::Folded, ">\n a"), ScalarStyle::Block);
}

fn matching(line: &str) -> FileUnit {
    unit_with(&format!("    expect:\n      body:\n        match:\n          {line}\n"))
}

#[test]
fn a_matcher_under_a_plain_key_is_v2217() {
    let nested = matching("payment: {type: card, amount: {$gt: 0}}");
    let [found] = &nested.diagnostics.iter().collect::<Vec<_>>()[..] else { panic!("{:?}", nested.diagnostics) };
    assert_eq!((found.code, found.severity, found.fixes.len()), (Code::V2217, Severity::Error, 0));
    let every = matching("body.items: {$every: {price: {$gt: 0}}}");
    assert_eq!(codes(&every.diagnostics), [Code::V2217]);
}

#[test]
fn v2217_help_names_a_path_under_body_match() {
    let nested = matching("payment: {type: card, amount: {$gt: 0}}");
    let help = nested.diagnostics.iter().flat_map(|found| found.help.iter()).cloned().collect::<Vec<_>>().join(" ");
    assert!(
        help.contains("under `body.match`, name the field by its path, as in `payment.amount: {$gt: 0}`"),
        "{help}"
    );
    assert!(!help.contains("body.payment"), "{help}");
}

#[test]
fn a_matcher_in_a_list_item_is_v2217() {
    let listed = matching("items: [{price: {$gt: 0}}, {price: 2}]");
    assert_eq!(codes(&listed.diagnostics), [Code::V2217]);
}

#[test]
fn a_matcher_under_eq_stays_literal() {
    let escaped = matching("shape: {$eq: {amount: {$gt: 0}}}");
    assert!(escaped.diagnostics.is_empty(), "{:?}", escaped.diagnostics);
    assert!(matches!(pieces(&escaped)[..], [Piece::Matcher(Matcher::All(_))]));
}

#[test]
fn a_directive_under_a_plain_key_is_not_v2217() {
    let directive = matching("user: {name: {$cel: \"size(response.body.user.name) > 0\"}}");
    assert!(!codes(&directive.diagnostics).contains(&Code::V2217), "{:?}", directive.diagnostics);
}

#[test]
fn messages_fields_take_nested_matchers() {
    let errors =
        unit_with("    expect:\n      errors:\n        $some: {code: {$ne: TIMEOUT}, message: {$contains: slow}}\n");
    assert!(errors.diagnostics.is_empty(), "{:?}", errors.diagnostics);
}

#[test]
fn type_int_without_dollar_is_v1019_with_integer_fix() {
    let near = matching("id: {type: int}\n          flag: {type: bool}");
    assert_eq!(codes(&near.diagnostics), [Code::V2306, Code::V1019, Code::V2306, Code::V1019]);
    let certain: Vec<_> = near.diagnostics.iter().map(|found| found.fixes.iter().all(|fix| fix.certain)).collect();
    assert_eq!(certain, [false, true, false, true], "`int` is an alias, `type` is an old spelling (D952)");
    let texts: Vec<_> = near.diagnostics.iter().map(|found| found.fixes[0].edits[0].new_text.as_str()).collect();
    assert_eq!(texts, ["integer", "$type", "boolean", "$type"]);
}

#[test]
fn a_matcher_inside_a_status_list_says_write_it_alone() {
    let list = unit_with("    expect:\n      status: [401, {$gte: 500}]\n");
    let [found] = &list.diagnostics.iter().collect::<Vec<_>>()[..] else { panic!("{:?}", list.diagnostics) };
    assert_eq!(found.code, Code::V2302);
    assert_eq!(found.help, ["a matcher is written alone, not in a list"]);
    let plain = unit_with("    expect:\n      status: [401, {a: 1}]\n");
    let [found] = &plain.diagnostics.iter().collect::<Vec<_>>()[..] else { panic!("{:?}", plain.diagnostics) };
    assert!(found.help.is_empty(), "{:?}", found.help);
}

#[test]
fn a_status_range_help_offers_a_list_or_gte_lte() {
    let range = unit_with("    expect:\n      status: 200-204\n");
    let [found] = &range.diagnostics.iter().collect::<Vec<_>>()[..] else { panic!("{:?}", range.diagnostics) };
    assert_eq!(found.code, Code::V2303);
    assert!(found.help[0].contains("{$gte: 200, $lte: 204}") && found.help[0].contains("2xx"), "{:?}", found.help);
    let other = unit_with("    expect:\n      status: 999\n");
    let [found] = &other.diagnostics.iter().collect::<Vec<_>>()[..] else { panic!("{:?}", other.diagnostics) };
    assert!(found.help[0].starts_with("write a code from 100 to 599"), "{:?}", found.help);
}
