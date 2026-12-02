//! The renamed auth, path and certificate keys (D853, D874, D875, D883, D884): `vc check` reads
//! each old spelling as the new one and warns with V1019, and `vc check --fix` writes the new.

use crate::{Project, checks_clean, said};

/// A config with every old spelling of the auth keys, and a flow with `steps` and a `cache`.
const OLD_CONFIG: (&str, &str) = (
    "vibranium.config.yaml",
    concat!(
        "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\n",
        "auth:\n",
        "  - id: login\n    type: flow\n    cache: true\n    steps:\n      - id: token\n        method: POST\n",
        "        url: ${var.baseUrl}/login\n        save: {accessToken: '${response.body.token}'}\n",
        "    apply:\n      headers: {authorization: 'Bearer ${var.accessToken}'}\n",
        "  - id: web\n    type: oauth2AuthorizationCode\n    authorizeUrl: ${var.baseUrl}/authorize\n",
        "    tokenUrl: ${var.baseUrl}/token\n    clientId: cli\n",
        "  - id: again\n    type: oauth2Refresh\n    tokenUrl: ${var.baseUrl}/token\n    clientId: cli\n",
        "    refreshToken: x\n",
        "  - id: aws\n    type: awsSigV4\n    region: us-east-1\n    service: execute-api\n",
        "    accessKeyId: ${secret.AWS_KEY_ID}\n    secretAccessKey: ${secret.AWS_KEY}\n    payload: unsigned\n",
    ),
);

/// An api file synced from a spec named from the project root, the old way.
const SYNCED: (&str, &str) = (
    "services/users/users.api.yaml",
    "baseUrl: ${var.baseUrl}\nsource:\n  openapi: specs/users.yaml\napis:\n  - id: list\n    path: /users\n",
);

const SPEC: (&str, &str) = ("specs/users.yaml", "openapi: 3.1.0\ninfo: {title: users, version: '1'}\npaths: {}\n");

const SECRETS: (&str, &str) = (".env.schema", "# @sensitive\nAWS_KEY_ID=\n# @sensitive\nAWS_KEY=\n");

#[test]
fn the_old_auth_and_path_spellings_warn_and_check_still_passes() {
    let project = Project::new(&[OLD_CONFIG, SYNCED, SPEC, SECRETS]);
    let output = project.vc(&["check"]).output().unwrap();
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(0), "an old spelling is a warning\n{shown}");
    for old in
        ["`steps` is now `requests`", "`authorizeUrl` is now `authorizationUrl`", "`payload` is now `payloadSigning`"]
    {
        assert!(shown.contains(old), "{old}\n{shown}");
    }
    assert!(
        shown.contains("`cache` is no longer used") && shown.contains("`openapi` is written another way"),
        "{shown}"
    );
}

#[test]
fn fix_writes_the_new_spellings_and_the_project_checks_clean() {
    let project = Project::new(&[OLD_CONFIG, SYNCED, SPEC, SECRETS]);
    project.vc(&["check", "--fix", "--yes"]).assert().code(0);
    let config = project.read(OLD_CONFIG.0);
    for new in ["requests:", "authorizationUrl:", "type: oauth2RefreshToken", "payloadSigning: unsigned"] {
        assert!(config.contains(new), "{new}\n{config}");
    }
    for gone in ["steps:", "cache:", "authorizeUrl", "payload:"] {
        assert!(!config.contains(gone), "{gone}\n{config}");
    }
    assert!(project.read(SYNCED.0).contains("openapi: /specs/users.yaml"), "{}", project.read(SYNCED.0));
    checks_clean(&project);
}
