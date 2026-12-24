use std::path::{Path, PathBuf};

use vc_interfaces::RunId;
use vc_model::{PluginRef, Program, SourceFiles, StringTable};

use super::Chosen;
use crate::EngineError;
use crate::settings::{Named, Settings, Sourced};

fn program(formats: &[&str], dir: Option<&str>) -> Program {
    let mut program = Program::default();
    program.config.report_formats = formats.iter().map(|name| (*name).to_owned()).collect();
    program.config.reports_dir = dir.map(str::to_owned);
    program
}

fn flag(names: &[&str]) -> Settings {
    let formats = Named { names: names.iter().map(|name| (*name).to_owned()).collect(), origin: "--report".into() };
    Settings { formats: Some(formats), ..Settings::default() }
}

/// The choice for a project at `/p`.
fn choose(console: Option<&str>, settings: &Settings, program: &Program) -> Result<Chosen, EngineError> {
    super::choose(console, settings, program).map(|chosen| chosen.under(Path::new("/p")))
}

fn refusal(result: Result<Chosen, EngineError>) -> (String, Option<String>) {
    let error = result.unwrap_err();
    (error.to_string(), error.help())
}

#[test]
fn defaults_to_spec_and_ctrf_under_the_reports_folder() {
    let chosen = choose(None, &Settings::default(), &program(&[], None)).unwrap();
    let dir = PathBuf::from("/p/.vibranium/reports");
    let expected = Chosen {
        console: "spec".into(),
        files: vec!["ctrf".into()],
        dir,
        per_run: true,
        single_file: false,
        plugins: vec![],
        project: true,
    };
    assert_eq!(chosen, expected);
}

#[test]
fn each_run_gets_its_own_folder_unless_out_is_given() {
    let chosen = choose(None, &Settings::default(), &program(&[], None)).unwrap();
    let run = Some(RunId::new(42));
    assert_eq!(chosen.dir_for(run), PathBuf::from("/p/.vibranium/reports/42"));
    assert_eq!(chosen.dir_for(None), PathBuf::from("/p/.vibranium/reports"), "no history, no run folder");
    assert_eq!(chosen.flat(true).dir_for(run), PathBuf::from("/p/.vibranium/reports"));
}

#[test]
fn the_html_layout_comes_from_a_layer_else_the_config() {
    let mut config = program(&["html"], None);
    config.config.html_single_file = true;
    assert!(choose(None, &Settings::default(), &config).unwrap().single_file);
    let folder = Settings { html_single_file: Some(false), ..Settings::default() };
    assert!(!choose(None, &folder, &config).unwrap().single_file);
}

#[test]
fn the_config_formats_and_folder_apply_when_no_layer_names_any() {
    let chosen = choose(Some("json"), &Settings::default(), &program(&["junit"], Some("out"))).unwrap();
    assert_eq!((chosen.console.as_str(), chosen.files), ("json", vec!["junit".to_owned()]));
    assert_eq!(chosen.dir, PathBuf::from("/p/out"));
}

#[test]
fn a_flag_wins_over_the_config_and_an_absolute_out_stays() {
    let reports_dir = Some(Sourced { value: "/tmp/r".into(), origin: "--set".into() });
    let settings = Settings { reports_dir, ..flag(&["ctrf", "junit"]) };
    let chosen = choose(None, &settings, &program(&["junit"], Some("out"))).unwrap();
    assert_eq!((chosen.files.len(), chosen.dir, chosen.project), (2, PathBuf::from("/tmp/r"), false));
}

#[test]
fn a_folder_from_the_project_env_file_is_the_projects_and_one_from_the_user_is_not() {
    for (origin, project) in [(".env", true), ("VIB_REPORTS_DIR", false), ("--set", false), ("--out", false)] {
        let reports_dir = Some(Sourced { value: "../out".into(), origin: origin.into() });
        let chosen = choose(None, &Settings { reports_dir, ..Settings::default() }, &program(&[], None)).unwrap();
        assert_eq!(chosen.project, project, "{origin}");
    }
}

#[test]
fn a_planned_reporter_is_not_supported_yet() {
    let (reason, help) = refusal(choose(Some("dots"), &Settings::default(), &program(&[], None)));
    assert_eq!((reason.as_str(), help), ("--reporter: `dots` is not supported yet", None));
}

#[test]
fn a_name_on_the_wrong_flag_points_to_the_right_one() {
    let (reason, help) = refusal(choose(Some("junit"), &Settings::default(), &program(&[], None)));
    assert_eq!(reason, "--reporter: `junit` is a report file");
    assert_eq!(help.as_deref(), Some("pass it to `--report junit`"));
    let (reason, help) = refusal(choose(None, &flag(&["spec"]), &program(&[], None)));
    assert_eq!(reason, "--report: `spec` is a console format");
    assert_eq!(help.as_deref(), Some("pass it to `--reporter spec`"));
}

#[test]
fn an_unknown_name_lists_the_known_ones() {
    let (reason, help) = refusal(choose(Some("tap"), &Settings::default(), &program(&[], None)));
    assert_eq!(reason, "--reporter: unknown console format `tap`");
    assert_eq!(help.as_deref(), Some("the console formats are spec, json"));
    let (reason, help) = refusal(choose(None, &flag(&["xml"]), &program(&[], None)));
    assert_eq!(reason, "--report: unknown report format `xml`");
    assert_eq!(help.as_deref(), Some("the report formats are ctrf, junit, html"));
}

#[test]
fn a_configured_plugin_id_names_a_reporter_plugin_not_a_report_file() {
    let mut strings = StringTable::new();
    let id = strings.intern("acmeReport").unwrap();
    let mut configured = Program::new(strings, SourceFiles::default());
    configured.config.plugins = vec![PluginRef { id, source: "path:report".into(), config: None }];
    let chosen = choose(None, &flag(&["junit", "acmeReport"]), &configured).unwrap();
    assert_eq!((chosen.files, chosen.plugins), (vec!["junit".to_owned()], vec!["acmeReport".to_owned()]));
    let (reason, _) = refusal(choose(None, &flag(&["acmeReport"]), &program(&[], None)));
    assert_eq!(reason, "--report: unknown report format `acmeReport`");
}
