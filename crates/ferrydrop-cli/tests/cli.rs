//! Runs the real program: one process receives and another one sends.

#![allow(
    clippy::unwrap_used,
    reason = "a test should stop at the first problem"
)]

use std::{
    fs,
    io::{BufRead, BufReader},
    net::TcpListener,
    path::Path,
    process::{Child, Command, Output, Stdio},
};

const PROGRAM: &str = env!("CARGO_BIN_EXE_ferrydrop");

struct Receiver {
    process: Child,
    address: String,
    dir: tempfile::TempDir,
}

impl Receiver {
    fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let mut process = Command::new(PROGRAM)
            .args(["receive", "--yes", "--once", "--name", "Receiver"])
            .args(["--port", &port.to_string()])
            .arg("--config-dir")
            .arg(dir.path().join("config"))
            .arg("--dir")
            .arg(dir.path().join("inbox"))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();

        // The first line says that it is ready.
        let mut line = String::new();
        BufReader::new(process.stdout.as_mut().unwrap())
            .read_line(&mut line)
            .unwrap();
        assert!(line.contains("Ready to receive"), "got {line:?}");
        Self {
            process,
            address: format!("127.0.0.1:{port}"),
            dir,
        }
    }
}

fn send(config: &Path, options: &[&str]) -> Output {
    Command::new(PROGRAM)
        .arg("send")
        .arg("--config-dir")
        .arg(config)
        .args(["--port", "0", "--name", "Sender"])
        .args(options)
        .output()
        .unwrap()
}

#[test]
fn sends_a_file_to_another_process() {
    let mut receiver = Receiver::start();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("hello.txt");
    fs::write(&file, "hello").unwrap();

    let sent = send(
        dir.path(),
        &["--to", &receiver.address, file.to_str().unwrap()],
    );

    assert_eq!(sent.status.code(), Some(0), "{sent:?}");
    assert!(receiver.process.wait().unwrap().success());
    let saved = receiver.dir.path().join("inbox").join("hello.txt");
    assert_eq!(fs::read_to_string(saved).unwrap(), "hello");
}

#[test]
fn sends_a_text_to_another_process() {
    let mut receiver = Receiver::start();
    let dir = tempfile::tempdir().unwrap();

    let sent = send(dir.path(), &["--to", &receiver.address, "--text", "hello"]);

    assert_eq!(sent.status.code(), Some(0), "{sent:?}");
    assert!(receiver.process.wait().unwrap().success());
}

#[test]
fn writes_json_for_scripts() {
    let mut receiver = Receiver::start();
    let dir = tempfile::tempdir().unwrap();

    let sent = send(
        dir.path(),
        &["--json", "--to", &receiver.address, "--text", "hello"],
    );
    let failed = send(
        dir.path(),
        &["--json", "--to", "127.0.0.1:1", "missing.txt"],
    );

    assert_eq!(sent.status.code(), Some(0), "{sent:?}");
    assert!(receiver.process.wait().unwrap().success());
    let last = events(&sent).pop().unwrap();
    assert_eq!(last["event"], "transfer");
    assert_eq!(last["transfer"]["state"], "done");
    assert_eq!(events(&failed).pop().unwrap()["event"], "error");
}

#[test]
fn checks_this_computer() {
    let dir = tempfile::tempdir().unwrap();
    let checked = Command::new(PROGRAM)
        .args(["doctor", "--json", "--port", "0", "--config-dir"])
        .arg(dir.path())
        .output()
        .unwrap();

    let report = &events(&checked)[0];

    assert_eq!(report["event"], "report");
    let names: Vec<_> = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|check| check["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["Network", "Port", "Firewall", "Visibility", "AirDrop"]
    );
}

/// Reads one JSON object per line.
fn events(output: &Output) -> Vec<serde_json::Value> {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn uses_clear_exit_codes_for_problems() {
    let dir = tempfile::tempdir().unwrap();

    let missing = send(dir.path(), &["--to", "127.0.0.1:1", "missing.txt"]);
    let invalid = send(dir.path(), &["--to", "Phone"]);

    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).starts_with("Error: "));
    assert_eq!(invalid.status.code(), Some(2));
}
