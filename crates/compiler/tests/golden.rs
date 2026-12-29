//! Golden cases: each `tests/cases/<case>/project` is compiled, and its diagnostics, rendered
//! as text and as JSON, are compared with the case's `expected.txt.snap` and `expected.json.snap`.
//! Definition files are compiled; every other file in the project is an asset `$file` may name.
//! Like the engine, the harness then compiles again with the data and hook files a compile wanted.
//! `cargo insta review` updates them after a deliberate change.

use std::error::Error;
use std::path::Path;

use vc_diagnostics::{JsonRenderer, Render, TextRenderer};

#[path = "common/tree.rs"]
mod tree;

#[path = "common/compile.rs"]
mod compile;

use compile::compile;
use tree::read_tree;

type Outcome = Result<(), Box<dyn Error>>;

/// The secrets the TLS cases write in their configs, which no output may print (D353).
const TLS_SECRETS: [&str; 3] =
    ["hunter2", "MC4CAQAwBQYDK2VwBCIEIBNPUm4yBPU2X6pnB4Gw0z0bJqh5TdLmA1n1Rk8o2CNn", "BEGIN PRIVATE KEY"];

/// The AWS secret access key and session token the `awsSigV4` cases write as text (D440).
const AWS_SECRETS: [&str; 2] = ["wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY", "IQoJb3JpZ2luX2VjEXAMPLETOKEN"];

/// The signing keys and client secret the JWT cases write as text (D779).
const JWT_SECRETS: [&str; 5] = [
    "changeme-EXAMPLE",
    "JWTexampleJWTexample",
    "BEGIN PRIVATE KEY",
    "3q2-7wEXAMPLEsecretXyZ",
    "s3cr3t-client-EXAMPLE",
];

/// The text and JSON a case renders, or why it could not be read.
type Rendered = Result<(String, String), Box<dyn Error>>;

/// A case's diagnostics rendered as text and as JSON.
fn rendered(dir: &Path) -> Rendered {
    let project = dir.join("project");
    let mut read = Vec::new();
    read_tree(&project, &project, &mut read)?;
    let mut compiled = compile(read);
    compiled.diagnostics.sort();
    let text = TextRenderer::default().render(&compiled.diagnostics, &compiled.files)?;
    let json = JsonRenderer.render(&compiled.diagnostics, &compiled.files)?;
    assert_eq!(compiled.program.is_some(), !compiled.diagnostics.has_errors());
    Ok((text, json))
}

fn golden(case: &str) -> Outcome {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cases").join(case);
    let project = dir.join("project");
    let (text, json) = rendered(&dir)?;
    let mut settings = insta::Settings::clone_current();
    settings.set_snapshot_path(dir);
    settings.set_prepend_module_to_snapshot(false);
    settings.set_omit_expression(true);
    settings.set_input_file(project);
    settings.bind(|| {
        insta::assert_snapshot!("expected.txt", text);
        insta::assert_snapshot!("expected.json", json);
    });
    Ok(())
}

macro_rules! cases {
    ($($(#[$attribute:meta])* $case:ident),* $(,)?) => {
        $(
            #[test]
            $(#[$attribute])*
            fn $case() -> Outcome {
                golden(stringify!($case))
            }
        )*
    };
}

cases!(
    clean_sample,
    convention_renames_are_suggestions,
    a_step_pipe_is_checked,
    a_var_that_reads_itself,
    a_var_that_reads_itself_is_set_outside,
    an_auth_plugin_must_be_listed,
    a_text_schema_is_a_wrong_type,
    an_empty_threshold,
    near_names_are_suggestions,
    a_near_step_id_suggests_the_step_root,
    a_bare_body_in_save_is_response_body,
    an_uncalled_api_is_checked_alone,
    unknown_parts_of_request_run_iteration,
    an_unknown_alert_profile,
    v2302_says_what_to_write,
    wording_nits,
    wording_lints,
    wording_warnings,
    hints_for_one_word_slips,
    v2101_saved_by_a_shared_action,
    v2101_through_a_call_names_the_call,
    v1019_bare_matcher_help_has_no_decision_number,
    load_settings_that_cannot_work,
    a_valid_threshold_set_is_clean,
    grpc_clean,
    v1018_proto_unbuilt,
    v2319_unknown_rpc,
    v2320_body_field,
    v2321_exchange_kind,
    v1001_invalid_yaml,
    v1002_structure,
    v1002_tls_broken_pem,
    v1002_tls_passphrase,
    v1003_missing_version,
    v1003_newer_version,
    v1003_older_version,
    v1004_unknown_key,
    v1005_missing_key,
    v1005_poll_keys,
    v1006_duplicate_key,
    v1007_alias,
    v1008_tag,
    v1009_complex_key,
    v1010_two_documents,
    v1011_too_deep,
    tls_clean,
    v1005_mtls_client_cert,
    v1016_cert_two_ways,
    v1017_host_pattern,
    v2002_unknown_client_cert,
    v2105_tls_root,
    v2105_tls_var,
    v2211_tls_lone_keys,
    v4013_literal_key,
    sigv4_clean,
    v1002_sigv4_secret,
    v1005_sigv4_keys,
    v2302_sigv4_payload,
    v2316_sigv4_scope,
    v2317_schedule_cron,
    v2323_schedule_id,
    v2302_schedule_runner,
    v4014_literal_aws_key,
    jwt_clean,
    v1005_jwt_keys,
    v2318_client_assertion,
    v3210_short_hmac_key,
    v4015_literal_jwt_key,
    v2201_one_of,
    v2301_bad_unit,
    v2301_templated_timeout,
    v2302_wrong_type,
    v2302_below_least,
    v2302_above_most,
    v2303_bad_status,
    v2305_template_syntax,
    v2306_matcher_arg,
    v2308_unknown_pipe,
    v2105_unavailable_root,
    v2105_row_source,
    v2102_loop_root,
    v2102_iteration_root,
    loops_clean,
    cel_v2305_syntax,
    cel_v2306_regex,
    cel_v2105_root,
    cel_v2102_loop_root,
    v2001_duplicate_id,
    v2002_unknown_profile,
    v2003_unknown_api,
    v2006_reserved_id,
    v2004_file_not_found,
    v2004_spec_not_found,
    a_lone_sibling_file_is_not_a_fix,
    a_close_file_name_is_suggested,
    a_bare_path_found_from_the_root_gets_a_rooted_fix,
    one_text_where_a_list_goes,
    a_plural_whose_value_does_not_fit_is_suggested,
    v2101_unset_var,
    v2103_example_column,
    v2105_step_order,
    v2105_unknown_root,
    v2106_undeclared_secret,
    v2107_env_secret,
    v2205_cycle,
    v2210_shared_without_id,
    v2211_lone_keys,
    v2304_pipe_type,
    v2304_scalar_pipes,
    v3101_no_profile,
    v3102_default_profiles,
    v3103_skip_reason,
    v3104_expired_skip,
    v3201_shared_write,
    v3202_test_cache,
    v3203_deprecated_call,
    v3209_unselected_field,
    fakes_clean,
    v1005_generator_kind,
    v2002_unknown_fake,
    v2302_fake_args,
    v2302_generator_settings,
    v2309_from_reg_exp,
    v2310_header_name,
    v2311_redact_regex,
    v2312_body_schema,
    v2313_reports_dir,
    datasets_clean,
    v1001_csv_dataset,
    v1002_dataset_not_rows,
    v1012_dataset_outside,
    v2002_unknown_dataset,
    v2103_dataset_column,
    hooks_clean,
    // A hook's exports and imports are read by oxc, the `hooks` feature.
    #[cfg(feature = "hooks")]
    v2005_hook_export,
    #[cfg(feature = "hooks")]
    v2008_hook_import,
);

/// A client key or passphrase written in the config prints in no diagnostic, text or JSON,
/// whichever code reports a line near it (D353).
#[test]
fn tls_secrets_print_nowhere() -> Outcome {
    let cases = [
        "v1002_tls_broken_pem",
        "v1002_tls_passphrase",
        "v1016_cert_two_ways",
        "v2211_tls_lone_keys",
        "v4013_literal_key",
    ];
    print_nowhere(&cases, &TLS_SECRETS)
}

/// An AWS secret access key or session token written in the config prints in no diagnostic,
/// parsed or not (D440).
#[test]
fn aws_secrets_print_nowhere() -> Outcome {
    print_nowhere(&["v1002_sigv4_secret", "v4014_literal_aws_key"], &AWS_SECRETS)
}

/// A JWT signing key or a client secret written in the config prints in no diagnostic (D779).
#[test]
fn jwt_secrets_print_nowhere() -> Outcome {
    let cases = ["v2318_client_assertion", "v3210_short_hmac_key", "v4015_literal_jwt_key"];
    print_nowhere(&cases, &JWT_SECRETS)
}

/// Each case masks something and prints none of `secrets`.
fn print_nowhere(cases: &[&str], secrets: &[&str]) -> Outcome {
    for case in cases {
        let (text, json) = rendered(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cases").join(case))?;
        assert!(text.contains("•••"), "{case} masks nothing:\n{text}");
        for secret in secrets {
            assert!(!text.contains(secret) && !json.contains(secret), "{case} prints `{secret}`:\n{text}");
        }
    }
    Ok(())
}
