//! The demo's gRPC `demo.v1.GreeterService` (D843), on the real `vc demo` over h2c: `vc import
//! grpc` drafts it by reflection, and tests of the drafted api pass on its greeting and its
//! `INVALID_ARGUMENT`.

use std::fs;

use crate::demo_routes::{Demo, run};
use crate::said;

/// Two tests of the drafted `greeter#sayHello`.
const TESTS: (&str, &str) = (
    "services/greeter/hello.test.yaml",
    concat!(
        "tests:\n  - id: greetsAda\n    call: greeter#sayHello\n    body: {name: Ada}\n",
        "    expect: {status: OK, body: {equals: {message: 'Hello, Ada!'}}}\n",
        "  - id: refusesAnEmptyName\n    call: greeter#sayHello\n    body: {name: ''}\n",
        "    expect:\n      status: INVALID_ARGUMENT\n      cel:\n        says why: 'response.statusMessage == \"name is required\"'\n",
    ),
);

#[test]
fn reflection_drafts_the_greeter_and_its_tests_pass() {
    let demo = Demo::start();
    let project = demo.project("", &[]);
    let url = format!("grpc://127.0.0.1:{}", demo.port);
    let import = project.vc(&["import", "grpc", &url]).output().unwrap();
    assert_eq!(import.status.code(), Some(0), "{}", said(&import));
    let api = fs::read_to_string(project.path().join("services/greeter/greeter.api.yaml")).unwrap();
    assert!(api.contains("  service: demo.v1.GreeterService\n  reflection: true\n"), "{api}");
    assert!(api.contains("  - id: sayHello\n    name: Say hello\n    grpc:\n      rpc: SayHello\n"), "{api}");
    project.write(TESTS.0, TESTS.1);
    let (code, finished) = run(&project);
    assert_eq!(code, Some(0), "{finished:#?}");
    assert_eq!(finished.len(), 2, "{finished:#?}");
}
