//! Where the window may go (D1596): only the server it bound. An `https:` link opens in the
//! system browser instead, and anything else is refused, so the window never shows remote
//! content. Pure, so the whole table is tested without a webview.

use tauri::Url;

/// What to do with a navigation, a new window or a download.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Navigation {
    /// A page of the server this app bound: the window goes there.
    Allow,
    /// An `https:` link: the window stays, and the system browser opens it.
    OpenOutside,
    /// Anything else: nothing happens.
    Refuse,
}

/// What a navigation to `url` does, for a server bound to `127.0.0.1:port`. The host must be
/// the `127.0.0.1` literal, never `localhost`, which a hosts file can point elsewhere.
pub fn decide(url: &Url, port: u16) -> Navigation {
    let bound = url.scheme() == "http" && url.host_str() == Some("127.0.0.1") && url.port() == Some(port);
    if bound && url.username().is_empty() && url.password().is_none() {
        Navigation::Allow
    } else if url.scheme() == "https" && url.host_str().is_some() {
        Navigation::OpenOutside
    } else {
        Navigation::Refuse
    }
}

#[cfg(test)]
mod tests {
    use tauri::Url;

    use super::{Navigation, decide};

    const PORT: u16 = 7431;

    fn decided(url: &str) -> Navigation {
        decide(&Url::parse(url).unwrap(), PORT)
    }

    #[test]
    fn only_the_bound_server_is_shown_in_the_window() {
        for url in ["http://127.0.0.1:7431/", "http://127.0.0.1:7431/runs/4?x=1#top", "http://127.0.0.1:7431/?token=a"]
        {
            assert_eq!(decided(url), Navigation::Allow, "{url}");
        }
    }

    #[test]
    fn an_https_link_opens_in_the_system_browser() {
        for url in ["https://v007m.github.io/vc-rs/", "https://127.0.0.1:7431/", "https://example.com:8443/a"] {
            assert_eq!(decided(url), Navigation::OpenOutside, "{url}");
        }
    }

    #[test]
    fn everything_else_is_refused() {
        let refused = [
            "http://127.0.0.1:7432/",
            "http://127.0.0.1/",
            "http://localhost:7431/",
            "http://127.0.0.2:7431/",
            "http://[::1]:7431/",
            "http://user:pass@127.0.0.1:7431/",
            "http://example.com/",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<b>x</b>",
            "vibranium://open?project=/tmp",
            "tauri://localhost/",
            "about:blank",
            "ftp://127.0.0.1:7431/",
        ];
        for url in refused {
            assert_eq!(decided(url), Navigation::Refuse, "{url}");
        }
    }
}
