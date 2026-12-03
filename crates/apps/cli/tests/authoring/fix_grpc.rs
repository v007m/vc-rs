//! The `grpc` block of a `grpc` api (D852): the old `rpc: Name` is read as it and warns with
//! V1019, and `vc check --fix` writes `grpc: {rpc: Name}` so the project checks clean. A JSON file has no
//! fix for a moved key, so it only warns.

use crate::{Project, checks_clean, said};

const CONFIG: (&str, &str) = (
    "vibranium.config.yaml",
    "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\n",
);

/// An old `rpc`, and one beside a file-level `grpc` block, which stays where it is.
const ORDERS: (&str, &str) = (
    "services/orders/orders.api.yaml",
    concat!(
        "type: grpc\nbaseUrl: ${var.baseUrl}\ngrpc:\n  service: shop.v1.Orders\n  reflection: true\napis:\n",
        "  - id: getOrder\n    rpc: GetOrder\n    body: {orderId: o-1}\n",
        "  - id: watch\n    grpc:\n      rpc: Watch\n    exchange:\n      - receive: {data: {match: {id: o-1}}}\n",
    ),
);

const JSON_ORDERS: (&str, &str) = (
    "services/json/json.api.json",
    r#"{"type": "grpc", "baseUrl": "${var.baseUrl}", "grpc": {"service": "shop.v1.Orders", "reflection": true}, "apis": [{"id": "getOrder", "rpc": "GetOrder"}]}"#,
);

#[test]
fn the_old_rpc_warns_and_check_still_passes() {
    let project = Project::new(&[CONFIG, ORDERS]);
    let output = project.vc(&["check"]).output().unwrap();
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(0), "an old spelling is a warning\n{shown}");
    assert_eq!(shown.matches("V1019").count(), 1, "{shown}");
}

#[test]
fn fix_moves_the_rpc_into_the_grpc_block_and_leaves_the_files_own_block() {
    let project = Project::new(&[CONFIG, ORDERS]);
    project.vc(&["check", "--fix", "--yes"]).assert().code(0);
    let orders = project.read(ORDERS.0);
    assert!(orders.contains("grpc:\n  service: shop.v1.Orders\n  reflection: true\n"), "{orders}");
    assert!(orders.contains("    grpc:\n      rpc: GetOrder\n"), "{orders}");
    assert!(!orders.contains("\n    rpc:"), "{orders}");
    checks_clean(&project);
}

#[test]
fn a_json_api_file_reads_the_block_and_warns_on_the_old_key_without_a_fix() {
    let project = Project::new(&[CONFIG, JSON_ORDERS]);
    let output = project.vc(&["check"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert!(said(&output).contains("V1019"), "{}", said(&output));
    let written = JSON_ORDERS.1.replace(r#""rpc": "GetOrder""#, r#""grpc": {"rpc": "GetOrder"}"#);
    project.write(JSON_ORDERS.0, &written);
    checks_clean(&project);
}
