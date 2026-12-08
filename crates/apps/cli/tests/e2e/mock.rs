//! `vc mock` (D993–D1003): it prints its address, routes and a `--set vars.<name>` hint, answers
//! until Ctrl-C (exit 0) with one stdout line per request, keeps a create for the session,
//! refuses a request that does not fit its api with V5137, and exits 2 for a port in use or
//! nothing to serve.

use std::net::TcpListener;

use crate::{CONFIG, Project, USERS, said};

#[test]
fn a_selector_that_names_nothing_exits_2() {
    let project = Project::new(&[CONFIG, USERS]);
    let output = project.vc(&["mock", "nope", "--port", "0"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(said(&output).contains("`nope`"), "{}", said(&output));
}

#[test]
fn a_port_in_use_exits_2_naming_it() {
    let project = Project::new(&[CONFIG, USERS]);
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = held.local_addr().unwrap().port().to_string();
    let output = project.vc(&["mock", "--port", &port]).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(said(&output).contains(&format!("cannot listen on 127.0.0.1:{port}")), "{}", said(&output));
}

#[cfg(unix)]
mod served {
    use std::io::{BufRead as _, BufReader, Read as _, Write as _};
    use std::net::TcpStream;
    use std::process::{Child, ChildStdout, Command, Stdio};
    use std::thread::JoinHandle;
    use std::time::Duration;

    use assert_cmd::cargo::cargo_bin;
    use serde_json::Value;

    use crate::{CONFIG, Project, USERS};

    /// `vc mock --port 0 <args>` serving a project, with its lines up to the `--set` hint read.
    struct Mock {
        child: Child,
        stdout: BufReader<ChildStdout>,
        logs: JoinHandle<String>,
        port: String,
        started: Vec<String>,
    }

    impl Mock {
        fn start(project: &Project, args: &[&str]) -> Self {
            let mut vc = Command::new(cargo_bin!("vc"));
            vc.current_dir(project.path()).args(["mock", "--port", "0"]).args(args).env("NO_COLOR", "1");
            vc.env("HOME", project.home()).env("XDG_CONFIG_HOME", project.home());
            let mut child = vc.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            let mut stdout = BufReader::new(child.stdout.take().unwrap());
            let mut stderr = child.stderr.take().unwrap();
            let logs = std::thread::spawn(move || {
                let mut text = String::new();
                stderr.read_to_string(&mut text).map(|_| text).unwrap()
            });
            let mut started = Vec::new();
            while !started.last().is_some_and(|line: &String| line.starts_with("point tests here")) {
                let mut line = String::new();
                assert_ne!(stdout.read_line(&mut line).unwrap(), 0, "{started:?}");
                started.push(line.trim_end().to_owned());
            }
            let rest = started[0].strip_prefix("vc mock: http://127.0.0.1:").unwrap();
            let port = rest.split_once(' ').unwrap().0.to_owned();
            Self { child, stdout, logs, port, started }
        }

        /// One HTTP/1.1 exchange; the status and the body, `Null` when it is not JSON.
        fn http(&self, line: &str, body: &str) -> (u16, Value) {
            let mut stream = TcpStream::connect(format!("127.0.0.1:{}", self.port)).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
            let request = format!(
                "{line} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(request.as_bytes()).unwrap();
            let mut reply = String::new();
            let _ = stream.read_to_string(&mut reply);
            let (head, body) = reply.split_once("\r\n\r\n").unwrap();
            let status = head.split(' ').nth(1).unwrap().parse().unwrap();
            (status, serde_json::from_str(body).unwrap_or(Value::Null))
        }

        /// Ends it with Ctrl-C and exit 0; what it printed after its first lines, then its stderr.
        fn stop(mut self) -> (String, String) {
            crate::interrupted(&mut self.child, &mut self.stdout, self.logs)
        }
    }

    #[test]
    fn serves_the_routes_keeps_a_create_and_logs_each_request_until_ctrl_c() {
        let project = Project::new(&[CONFIG, USERS]);
        let mock = Mock::start(&project, &["--seed", "7"]);
        let url = format!("http://127.0.0.1:{}", mock.port);
        assert_eq!(
            mock.started,
            [
                format!("vc mock: {url} (3 apis, seed 7)"),
                "GET /users  users#list  generated, crud".to_owned(),
                "POST /users  users#create  generated, crud".to_owned(),
                "DELETE /users/${var.userId}  users#remove  generated, crud".to_owned(),
                format!("point tests here: --set vars.baseUrl={url}"),
            ]
        );
        let (status, made) = mock.http("POST /users", r#"{"name":"Ada"}"#);
        assert_eq!((status, &made["name"]), (201, &Value::from("Ada")), "{made}");
        let id = made["id"].to_string().trim_matches('"').to_owned();
        let (status, listed) = mock.http("GET /users", "");
        assert_eq!((status, listed.as_array().map(Vec::len)), (200, Some(1)), "{listed}");
        let (status, refused) = mock.http("POST /users", "{}");
        assert_eq!(
            (status, &refused["code"], &refused["problems"][0]["path"]),
            (400, &"V5137".into(), &"body.name".into())
        );
        assert_eq!(mock.http(&format!("DELETE /users/{id}"), "").0, 204);
        assert_eq!(mock.http(&format!("DELETE /users/{id}"), "").0, 404);
        assert_eq!(mock.http("GET /nope", "").0, 404);
        let (log, stderr) = mock.stop();
        let expected = [
            "POST /users -> 201 users#create (crud)".to_owned(),
            "GET /users -> 200 users#list (crud)".to_owned(),
            "POST /users -> 400 users#create (V5137)".to_owned(),
            format!("DELETE /users/{id} -> 204 users#remove (crud)"),
            format!("DELETE /users/{id} -> 404 users#remove (crud)"),
            "GET /nope -> 404".to_owned(),
        ];
        assert_eq!(log.lines().collect::<Vec<_>>(), expected, "{stderr}");
        assert!(!stderr.contains("warning"), "{stderr}");
    }

    #[test]
    fn a_selector_and_the_fault_flags_shape_what_is_served() {
        let project = Project::new(&[CONFIG, USERS]);
        let flags = [
            "users#create",
            "--stateless",
            "--no-validate",
            "--delay",
            "1ms",
            "--error-rate",
            "100%",
            "--error-status",
            "503",
        ];
        let mock = Mock::start(&project, &flags);
        assert!(mock.started[0].contains("(1 api, seed "), "{:?}", mock.started);
        assert_eq!((mock.started.len(), mock.started[1].as_str()), (3, "POST /users  users#create  generated"));
        let (status, fault) = mock.http("POST /users", "{}");
        assert_eq!((status, &fault["code"]), (503, &"fault".into()), "{fault}");
        assert_eq!(mock.http("GET /users", "").0, 503);
        let (log, _) = mock.stop();
        assert_eq!(log.lines().collect::<Vec<_>>(), ["POST /users -> 503 (fault)", "GET /users -> 503 (fault)"]);
    }
}
