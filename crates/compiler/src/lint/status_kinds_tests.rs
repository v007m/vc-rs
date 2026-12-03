use std::collections::BTreeSet;

use vc_diagnostics::Code;
use vc_model::SourcePath;

use crate::testing::{file, spots};
use crate::{CompileInput, Compiled};

const CONFIG: &str =
    "syntaxVersion: 2\nproject: shop\nvars: {baseUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n";

const PROTO: &str = "syntax = \"proto3\";\npackage shop.v1;\nservice Orders { rpc GetOrder (Req) returns (Req); }\nmessage Req { string id = 1; }\n";

/// A project of a `grpc` api file whose one api has the extra lines `grpc`, an http api file
/// whose one api has `http`, and a test file of `tests`.
fn compile(grpc: &str, http: &str, tests: &str) -> Compiled {
    let orders = format!(
        "type: grpc\nbaseUrl: ${{var.baseUrl}}\ngrpc:\n  service: shop.v1.Orders\n  proto: shop/v1/orders.proto\napis:\n  - id: getOrder\n    grpc: {{rpc: GetOrder}}\n{grpc}"
    );
    let users = format!("baseUrl: ${{var.baseUrl}}\napis:\n  - id: getUser\n    path: /users/1\n{http}");
    let files = vec![
        file("vibranium.config.yaml", CONFIG),
        file("proto/shop/v1/orders.proto", PROTO),
        file("services/orders/orders.api.yaml", &orders),
        file("services/users/users.api.yaml", &users),
        file("services/orders/flow.test.yaml", &format!("tests:\n{tests}")),
    ];
    let assets: BTreeSet<SourcePath> = [SourcePath::new("proto/shop/v1/orders.proto").unwrap()].into();
    crate::compile(CompileInput { files, assets: Some(assets), ..CompileInput::default() })
}

fn found(compiled: &Compiled) -> Vec<(Code, u32, String)> {
    let messages = compiled.diagnostics.iter().map(|found| found.message.clone());
    spots(compiled).into_iter().zip(messages).map(|((code, line, ..), message)| (code, line, message)).collect()
}

#[test]
fn each_kind_of_status_is_clean_on_its_own_kind_of_api() {
    let compiled = compile(
        "    expect: {status: [OK, NOT_FOUND, 5]}\n    saveOn: OK\n",
        "    expect: {status: [200, 4xx]}\n    saveOn: 2xx\n",
        "  - id: getsOrder\n    call: orders#getOrder\n    expect: {status: UNAVAILABLE}\n",
    );
    assert_eq!(found(&compiled), []);
}

#[test]
fn an_http_status_on_a_grpc_api_is_v2303_once_at_its_line() {
    let tests = "  - id: getsOrder\n    call: orders#getOrder\n  - id: getsAgain\n    call: orders#getOrder\n";
    let compiled = compile("    expect: {status: 200}\n", "", tests);
    let message = "`200` is an HTTP status, but the api is a `grpc` api, which answers with a gRPC code";
    assert_eq!(found(&compiled), [(Code::V2303, 9, message.to_owned())]);
    let help = compiled.diagnostics.iter().flat_map(|found| found.help.clone()).collect::<Vec<_>>();
    assert_eq!(help, ["write a gRPC code by name, such as `OK` or `NOT_FOUND`"]);
}

#[test]
fn a_grpc_code_on_an_http_api_or_its_call_is_v2303() {
    let tests = "  - id: getsUser\n    call: users#getUser\n    expect: {status: NOT_FOUND}\n";
    let compiled = compile("", "    expect: {status: [200, 5]}\n", tests);
    let found = found(&compiled);
    let codes: Vec<_> = found.iter().map(|(code, line, _)| (*code, *line)).collect();
    assert_eq!(codes, [(Code::V2303, 5), (Code::V2303, 4)], "{found:?}");
    assert!(found[0].2.starts_with("`NOT_FOUND` is a gRPC code, but the api is not"), "{found:?}");
    assert!(found[1].2.starts_with("`NOT_FOUND` is a gRPC code") || found[1].2.starts_with("`5` is"), "{found:?}");
}

#[test]
fn a_written_save_on_of_the_wrong_kind_is_v2303() {
    let compiled = compile("    saveOn: 2xx\n", "    saveOn: [OK]\n", "  - id: getsUser\n    call: users#getUser\n");
    let messages: Vec<_> = found(&compiled).into_iter().map(|(code, _, message)| (code, message)).collect();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(messages.iter().all(|(code, _)| *code == Code::V2303), "{messages:?}");
    assert!(messages.iter().any(|(_, message)| message.starts_with("`2xx` is an HTTP status")), "{messages:?}");
    assert!(messages.iter().any(|(_, message)| message.starts_with("`OK` is a gRPC code")), "{messages:?}");
}
