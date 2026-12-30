//! `build --with-rvdb` and its endpoint: which setting wins, and that neither a
//! failure nor the help repeats a URL that carries a password or a key. The
//! only addresses contacted are ports that the tests open on 127.0.0.1.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::Command;

const VOCABULARY: &str = r#"version: 1
namespace: "urn:ngm:class:"
types:
  Class: { owl: "owl:Class", required: [resource, status] }
relations:
  is-a: { owl: "rdfs:subClassOf" }
"#;

const SECRETS: [&str; 3] = ["made-up-user", "made-up-password", "made-up-key"];

fn endpoint(port: u16) -> String {
    let [user, password, key] = SECRETS;
    format!("http://{user}:{password}@127.0.0.1:{port}/v1/embeddings?key={key}")
}

/// A service that answers one request with `status`.
fn service(status: u16) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream);
        let (mut line, mut length) = (String::new(), 0);
        while reader.read_line(&mut line).unwrap() > 2 {
            let lower = line.to_ascii_lowercase();
            if let Some(n) = lower.strip_prefix("content-length:") {
                length = n.trim().parse().unwrap();
            }
            line.clear();
        }
        reader.read_exact(&mut vec![0; length]).unwrap();
        let answer =
            format!("HTTP/1.1 {status} No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        reader.get_mut().write_all(answer.as_bytes()).unwrap();
    });
    port
}

/// Everything a failing `build --with-rvdb` prints.
fn build(flag: Option<&str>, variable: Option<&str>) -> String {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(repo.join("ontology")).unwrap();
    std::fs::create_dir_all(repo.join("knowledge")).unwrap();
    std::fs::write(repo.join("ontology/vocabulary.yaml"), VOCABULARY).unwrap();
    std::fs::write(
        repo.join("knowledge/Foo.md"),
        "---\ntype: Class\npublic: true\nstatus: stable\nresource: urn:ngm:class:foo\n---\nA page.\n",
    )
    .unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_ontomark"));
    command
        .env_remove("ONTOMARK_EMBED_ENDPOINT")
        .arg("--repo")
        .arg(&repo)
        .args(["build", "--vault", "knowledge", "--with-rvdb", "--out"])
        .arg(dir.path().join("www"));
    if let Some(url) = flag {
        command.args(["--embed-endpoint", url]);
    }
    if let Some(url) = variable {
        command.env("ONTOMARK_EMBED_ENDPOINT", url);
    }
    let output = command.output().expect("the ontomark binary runs");
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{text}");
    text
}

fn names_the_settings_and_no_secret(text: &str) {
    for setting in ["--embed-endpoint", "ONTOMARK_EMBED_ENDPOINT"] {
        assert!(text.contains(setting), "{text}");
    }
    for part in SECRETS.iter().chain(&["127.0.0.1"]) {
        assert!(!text.contains(part), "{text}");
    }
}

#[test]
fn a_refusal_gives_the_status_and_not_the_url() {
    let text = build(Some(&endpoint(service(401))), None);
    assert!(
        text.contains("embedding request failed: HTTP status 401"),
        "{text}"
    );
    names_the_settings_and_no_secret(&text);
}

#[test]
fn a_network_error_gives_its_kind_and_not_the_url() {
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let text = build(Some(&endpoint(port)), None);
    assert!(
        text.contains("embedding request failed: Connection Failed"),
        "{text}"
    );
    names_the_settings_and_no_secret(&text);
}

#[test]
fn the_flag_wins_over_the_variable() {
    let variable = endpoint(service(503));
    let text = build(Some(&endpoint(service(401))), Some(&variable));
    assert!(text.contains("HTTP status 401"), "{text}");
    let text = build(None, Some(&variable));
    assert!(text.contains("HTTP status 503"), "{text}");
    names_the_settings_and_no_secret(&text);
}

#[test]
fn the_help_shows_the_default_and_not_the_variables_value() {
    for help in ["--help", "-h"] {
        let output = Command::new(env!("CARGO_BIN_EXE_ontomark"))
            .args(["build", help])
            .env("ONTOMARK_EMBED_ENDPOINT", endpoint(9))
            .output()
            .expect("the ontomark binary runs");
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            text.contains("[default: http://localhost:9997/v1/embeddings]"),
            "{text}"
        );
        names_the_settings_and_no_secret(&text);
    }
}
