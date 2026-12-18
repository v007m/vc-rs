use std::fs;

use vc_contracts::engine::v1 as wire;

use super::{plugin_add, plugin_list, plugin_remove, test_alert};
use crate::Code;
use crate::engine_fixture::{SECRET, project};

const MANIFEST: &str = concat!(
    "id: report\nversion: 1.0.0\ntype: reporter\n",
    "entry: {command: python3, args: [report.py]}\n",
    "permissions: {secrets: [reportToken], hosts: [api.example.com]}\n",
);

fn add(source: &str, expected: Option<String>) -> wire::PluginAddRequest {
    wire::PluginAddRequest { source: source.into(), write: expected.is_some(), expected_digest: expected }
}

#[tokio::test]
async fn a_plugin_is_previewed_added_with_the_digest_listed_then_removed() {
    let (dir, api) = project();
    fs::create_dir_all(dir.path().join("plugin")).unwrap();
    fs::write(dir.path().join("plugin/vibranium.plugin.yaml"), MANIFEST).unwrap();
    let preview = plugin_add(api.clone(), add("path:plugin", None)).await.unwrap();
    let manifest = preview.manifest.clone().unwrap();
    assert_eq!((manifest.id.as_str(), manifest.kind.as_str()), ("report", "reporter"));
    let asked = manifest.permissions.unwrap();
    assert_eq!((asked.network.as_slice(), asked.redacted), (&["api.example.com".to_owned()][..], Some(true)));
    assert_eq!(
        preview.files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(),
        ["vibranium.config.yaml", "vibranium.lock"]
    );
    assert!(!dir.path().join("vibranium.lock").exists());

    let stale = plugin_add(api.clone(), add("path:plugin", Some("0".into()))).await.unwrap_err();
    assert_eq!(stale.code, Code::Aborted);
    plugin_add(api.clone(), add("path:plugin", Some(preview.digest))).await.unwrap();
    let listed = plugin_list(api.clone(), wire::PluginListRequest {}).await.unwrap();
    let plugin = &listed.plugins[0];
    assert_eq!((plugin.id.as_str(), plugin.source.as_str()), ("report", "path:plugin"));
    assert_eq!((plugin.state.as_str(), plugin.detail.as_str()), ("ready", "ready"));
    assert_eq!(plugin.granted.clone().unwrap().secrets, ["reportToken"]);

    let request = wire::PluginRemoveRequest { id: "report".into(), ..Default::default() };
    let removal = plugin_remove(api.clone(), request).await.unwrap();
    let request = wire::PluginRemoveRequest { id: "report".into(), write: true, expected_digest: Some(removal.digest) };
    plugin_remove(api.clone(), request).await.unwrap();
    assert_eq!(plugin_list(api, wire::PluginListRequest {}).await.unwrap().plugins, []);
    assert!(!dir.path().join(".vibranium/plugins/report").exists());
}

#[tokio::test]
async fn a_source_outside_the_project_or_not_a_registry_package_is_invalid_and_not_echoed() {
    let (_dir, api) = project();
    for source in ["path:../sekrit", "path:/sekrit", "npm:file:../sekrit", "npm:git+https://u:sekrit@example.com/r.git"]
    {
        let error = plugin_add(api.clone(), add(source, None)).await.unwrap_err();
        assert_eq!(error.code, Code::InvalidArgument, "{source}");
        assert!(!format!("{error:?}").contains("sekrit"), "{source}: {error:?}");
    }
    let request = wire::PluginRemoveRequest { id: "../sekrit".into(), ..Default::default() };
    let error = plugin_remove(api, request).await.unwrap_err();
    assert_eq!(error.code, Code::InvalidArgument);
    assert!(!format!("{error:?}").contains("sekrit"), "{error:?}");
}

#[tokio::test]
async fn a_test_alert_takes_the_run_checks_and_reports_each_channel_without_its_url() {
    let (dir, api) = project();
    let config = fs::read_to_string(dir.path().join("vibranium.config.yaml")).unwrap();
    let alerts = format!("alerts:\n  - notify:\n      - webhook: {{url: 'http://127.0.0.1:9/hook?key={SECRET}'}}\n");
    fs::write(dir.path().join("vibranium.config.yaml"), format!("{config}{alerts}")).unwrap();
    let request = wire::TestAlertRequest { sets: vec!["reports.dir=../out".into()], ..Default::default() };
    assert_eq!(test_alert(api.clone(), request).await.unwrap_err().code, Code::InvalidArgument);

    let sent = test_alert(api, wire::TestAlertRequest::default()).await.unwrap().sent;
    assert_eq!((sent.len(), sent[0].rule, sent[0].channel.as_str()), (1, 1, "webhook"));
    assert!(sent[0].error.is_some(), "nothing listens on port 9");
    assert!(!format!("{sent:?}").contains(SECRET), "{sent:?}");
}

#[tokio::test]
async fn a_scorer_plugin_shows_its_scorers_and_redacted_false_as_asked_and_granted() {
    let (dir, api) = project();
    let manifest = concat!(
        "id: guard\nversion: 0.1.0\ntype: scorer\nentry: {command: python3, args: [guard.py]}\n",
        "permissions: {redacted: false}\nscorers:\n  - name: toxicity\n    schema: {type: object}\n",
    );
    fs::create_dir_all(dir.path().join("guard")).unwrap();
    fs::write(dir.path().join("guard/vibranium.plugin.yaml"), manifest).unwrap();
    let preview = plugin_add(api.clone(), add("path:guard", None)).await.unwrap();
    let asked = preview.manifest.clone().unwrap();
    assert_eq!(
        (asked.scorers.as_slice(), asked.permissions.unwrap().redacted),
        (&["toxicity".to_owned()][..], Some(false))
    );
    plugin_add(api.clone(), add("path:guard", Some(preview.digest))).await.unwrap();
    let listed = plugin_list(api, wire::PluginListRequest {}).await.unwrap();
    assert_eq!(listed.plugins[0].granted.clone().unwrap().redacted, Some(false));
}

#[tokio::test]
async fn a_format_plugin_shows_its_formats_and_redacted_false_as_asked_and_granted() {
    let (dir, api) = project();
    let manifest = concat!(
        "id: geminiArray\nversion: 0.1.0\ntype: format\nentry: {command: python3, args: [gemini_array.py]}\n",
        "permissions: {redacted: false}\nformats:\n  - name: gemini-array\n",
    );
    fs::create_dir_all(dir.path().join("geminiArray")).unwrap();
    fs::write(dir.path().join("geminiArray/vibranium.plugin.yaml"), manifest).unwrap();
    let preview = plugin_add(api.clone(), add("path:geminiArray", None)).await.unwrap();
    let asked = preview.manifest.clone().unwrap();
    assert_eq!(
        (asked.kind.as_str(), asked.formats.as_slice(), asked.scorers.len(), asked.permissions.unwrap().redacted),
        ("format", &["gemini-array".to_owned()][..], 0, Some(false))
    );
    plugin_add(api.clone(), add("path:geminiArray", Some(preview.digest))).await.unwrap();
    let listed = plugin_list(api, wire::PluginListRequest {}).await.unwrap();
    assert_eq!(listed.plugins[0].granted.clone().unwrap().redacted, Some(false));
}
