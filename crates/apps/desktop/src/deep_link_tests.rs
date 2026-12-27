use std::path::PathBuf;

use tauri::Url;

use super::{Link, Opened, Refusal, View, opened, parse, view};

/// An absolute project folder on this platform.
fn project() -> PathBuf {
    PathBuf::from(if cfg!(windows) { r"C:\work\shop" } else { "/work/shop" })
}

/// `vibranium://open` with `pairs` as its query, each encoded.
fn link(pairs: &[(&str, &str)]) -> Url {
    let mut url = Url::parse("vibranium://open").unwrap();
    for (key, value) in pairs {
        url.query_pairs_mut().append_pair(key, value);
    }
    url
}

fn folder() -> String {
    project().to_string_lossy().into_owned()
}

#[test]
fn a_link_opens_a_project_and_at_most_one_view() {
    let folder = folder();
    let cases = [
        (link(&[("project", &folder)]), None),
        (link(&[("project", &folder), ("view", "/runs/12")]), Some(View::Run(12))),
        (link(&[("project", &folder), ("view", "/tests/users.crud")]), Some(View::Tests("users.crud".to_owned()))),
        (link(&[("view", "/client"), ("project", &folder)]), Some(View::Client)),
    ];
    for (url, view) in cases {
        assert_eq!(parse(&url), Ok(Link { project: project(), view }), "{url}");
    }
    let slash = Url::parse(&link(&[("project", &folder)]).as_str().replacen("open?", "open/?", 1)).unwrap();
    assert_eq!(parse(&slash).map(|link| link.project), Ok(project()));
}

#[test]
fn anything_else_is_dropped_with_its_reason() {
    let folder = folder();
    let long = format!("{folder}{}", "/a".repeat(1100));
    let parent = format!("{folder}{}..{}x", std::path::MAIN_SEPARATOR, std::path::MAIN_SEPARATOR);
    let refused = [
        (link(&[("project", "work/shop")]), Refusal::BadProject),
        (link(&[("project", &parent)]), Refusal::BadProject),
        (link(&[("project", &format!("{folder}\0"))]), Refusal::BadProject),
        (link(&[]), Refusal::NoProject),
        (link(&[("view", "/client")]), Refusal::NoProject),
        (link(&[("project", &folder), ("view", "/settings")]), Refusal::BadView),
        (link(&[("project", &folder), ("run", "1")]), Refusal::BadKey),
        (link(&[("project", &folder), ("project", &folder)]), Refusal::BadKey),
        (link(&[("project", &long)]), Refusal::TooLong),
        (Url::parse(&format!("vibranium://run?project={folder}")).unwrap(), Refusal::NotOpen),
        (Url::parse(&format!("vibranium://open/x?project={folder}")).unwrap(), Refusal::NotOpen),
        (Url::parse(&format!("vibranium://me@open?project={folder}")).unwrap(), Refusal::NotOpen),
        (Url::parse(&format!("vibranium://open:80?project={folder}")).unwrap(), Refusal::NotOpen),
        (Url::parse(&format!("vibranium://open?project={folder}#top")).unwrap(), Refusal::NotOpen),
        (Url::parse(&format!("vc://open?project={folder}")).unwrap(), Refusal::NotOpen),
        (Url::parse("https://open/?project=/x").unwrap(), Refusal::NotOpen),
    ];
    for (url, refusal) in refused {
        assert_eq!(parse(&url), Err(refusal), "{url}");
    }
}

#[test]
fn only_the_views_in_the_registry_are_read() {
    assert_eq!(view("/runs/1"), Some(View::Run(1)));
    assert_eq!(view("/runs/999999999999999"), Some(View::Run(999_999_999_999_999)));
    assert_eq!(view("/tests/payments.refunds.partial"), Some(View::Tests("payments.refunds.partial".to_owned())));
    assert_eq!(view("/tests/my-area_2"), Some(View::Tests("my-area_2".to_owned())));
    assert_eq!(view("/client"), Some(View::Client));
    let unknown = [
        "/runs/0",
        "/runs/012",
        "/runs/",
        "/runs/1x",
        "/runs/1000000000000000",
        "/runs/live",
        "/tests/",
        "/tests/users..crud",
        "/tests/users/crud",
        "/tests/users.crud#getsUser",
        "/client/",
        "/clients",
        "/client?x=1",
        "runs/1",
        "",
    ];
    for text in unknown {
        assert_eq!(view(text), None, "{text}");
    }
    assert_eq!(view(&format!("/tests/{}", "a".repeat(201))), None);
    assert!(view(&format!("/tests/{}", "a".repeat(200))).is_some());
}

#[test]
fn a_file_url_is_a_folder_to_open() {
    let url = Url::from_directory_path(project()).unwrap();
    assert_eq!(opened(&url), Ok(Opened::Folder(project())));
    let link = link(&[("project", &folder())]);
    assert_eq!(opened(&link), Ok(Opened::Link(Link { project: project(), view: None })));
    assert_eq!(opened(&Url::parse("vibranium://nope").unwrap()), Err(Refusal::NotOpen));
}

#[test]
fn each_refusal_says_why_without_echoing_the_link() {
    let reasons = [
        Refusal::TooLong,
        Refusal::NotOpen,
        Refusal::NoProject,
        Refusal::BadProject,
        Refusal::BadView,
        Refusal::BadKey,
        Refusal::Remote,
    ];
    let texts: Vec<String> = reasons.iter().map(ToString::to_string).collect();
    assert_eq!(texts[0], "the link is too long");
    assert_eq!(texts[3], "the project must be an absolute path with no ..");
    assert_eq!(texts[6], "the project must be a folder on this computer");
    for text in &texts {
        assert!(!text.contains("work"), "{text}");
    }
}

#[test]
fn a_view_opens_its_page_on_the_bound_server_without_the_launch_token() {
    let base = Url::parse("http://127.0.0.1:7431/?token=secret#x").unwrap();
    let pages = [
        (View::Run(4), None, "http://127.0.0.1:7431/runs/4"),
        (View::Client, None, "http://127.0.0.1:7431/client"),
        (View::Tests("users.crud".to_owned()), None, "http://127.0.0.1:7431/tests"),
        (
            View::Tests("users.crud".to_owned()),
            Some("services/users/crud.test.yaml"),
            "http://127.0.0.1:7431/tests/editor?file=services%2Fusers%2Fcrud.test.yaml",
        ),
        (
            View::Page("/client?import=scratchpad&only=users%23getUser".to_owned()),
            None,
            "http://127.0.0.1:7431/client?import=scratchpad&only=users%23getUser",
        ),
        (View::Page("/runs".to_owned()), Some("ignored.test.yaml"), "http://127.0.0.1:7431/runs"),
    ];
    for (view, file, page) in pages {
        assert_eq!(view.page(&base, file).as_str(), page);
    }
}

#[test]
fn a_network_share_or_device_path_is_refused_on_every_platform() {
    let shares = [
        r"\\host\share\shop",
        "//host/share/shop",
        r"\\?\UNC\host\share\shop",
        r"\\?\C:\work\shop",
        r"\\.\pipe\shop",
        r"/\host\share",
        "/net/host/shop",
        "/net",
    ];
    for share in shares {
        assert_eq!(parse(&link(&[("project", share)])), Err(Refusal::Remote), "{share}");
    }
    let network = if cfg!(windows) { r"C:\network\shop" } else { "/network/shop" };
    assert!(parse(&link(&[("project", network)])).is_ok(), "only /net itself is a share");
}

#[test]
fn net_is_a_share_however_it_is_written() {
    for share in ["/./net/host/share", "/net/./host", "/net/", "/./net"] {
        assert_eq!(parse(&link(&[("project", share)])), Err(Refusal::Remote), "{share}");
    }
    if cfg!(windows) {
        return; // A path with no drive letter is not a project path there.
    }
    for folder in ["/netx/shop", "/work/net/shop"] {
        assert!(parse(&link(&[("project", folder)])).is_ok(), "{folder}");
    }
    let cased = parse(&link(&[("project", "/Net/host/share")]));
    if cfg!(target_os = "macos") {
        assert_eq!(cased, Err(Refusal::Remote), "macOS disks ignore case");
        assert_eq!(parse(&link(&[("project", "/NET")])), Err(Refusal::Remote));
    } else {
        assert!(cased.is_ok(), "elsewhere /Net is another folder");
    }
}

#[test]
fn a_file_url_with_a_host_is_refused() {
    for url in ["file://host/share/shop", "file://192.168.1.4/shop"] {
        assert_eq!(opened(&Url::parse(url).unwrap()), Err(Refusal::Remote), "{url}");
    }
    let local = Url::from_directory_path(project()).unwrap();
    assert!(opened(&local).is_ok());
}

#[test]
fn a_file_url_s_path_is_checked_as_a_link_s_project_is() {
    let file = |path: String| opened(&Url::from_file_path(path).unwrap());
    assert_eq!(file(format!("{}shop\u{202e}txt", folder())), Err(Refusal::BadProject), "a bidi mark");
    assert_eq!(file(format!("{}shop\nx", folder())), Err(Refusal::BadProject), "a line break");
    if cfg!(unix) {
        assert_eq!(opened(&Url::parse("file:///%2Fhost/share").unwrap()), Err(Refusal::Remote), "two separators");
        assert_eq!(opened(&Url::parse("file:///net/host/shop").unwrap()), Err(Refusal::Remote));
        assert_eq!(opened(&Url::parse("file:///work/%2e%2e/etc").unwrap()), Ok(Opened::Folder("/etc".into())));
    }
    assert_eq!(opened(&Url::from_directory_path(project()).unwrap()), Ok(Opened::Folder(project())));
}

#[test]
fn a_path_a_dialog_would_not_show_as_it_is_is_refused() {
    let marks =
        ['\n', '\r', '\t', '\u{1b}', '\u{7f}', '\u{85}', '\u{61c}', '\u{200e}', '\u{200f}', '\u{2028}', '\u{2029}'];
    let bidi =
        ['\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}'];
    for mark in marks.into_iter().chain(bidi) {
        let project = format!("{}shop{mark}txt", folder());
        assert_eq!(parse(&link(&[("project", &project)])), Err(Refusal::BadProject), "{mark:?}");
    }
    let accented = format!("{}café é 東京", folder());
    assert!(parse(&link(&[("project", &accented)])).is_ok(), "letters of any script are kept");
}

#[cfg(windows)]
#[test]
fn only_a_drive_letter_prefix_is_kept_on_windows() {
    assert!(parse(&link(&[("project", r"C:\work\shop")])).is_ok());
    assert_eq!(parse(&link(&[("project", r"C:work\shop")])), Err(Refusal::BadProject));
}
