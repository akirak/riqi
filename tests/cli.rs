use riqi::dictionary::build_kana_dictionary;
use riqi::server::{ServerConfig, start_server};
use serde_json::Value;
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixListener;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tempfile::TempDir;

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini_ipadic")
}

fn build_fixture_dictionary(dir: &TempDir) -> PathBuf {
    let dict = dir.path().join("dict");
    build_kana_dictionary(&fixture_dir(), &dict).unwrap();
    dict
}

fn riqi_command() -> Command {
    Command::new(env!("CARGO_BIN_EXE_riqi"))
}

#[test]
fn temporary_convert_prints_compact_json_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let dict = build_fixture_dictionary(&dir);
    let output = riqi_command()
        .args(["convert", "--temporary", "--dictionary"])
        .arg(&dict)
        .arg("かき")
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1);
    let response: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(response["candidates"][0]["text"], "柿");
    assert_eq!(response["candidates"][0]["score"], 1000);
    assert!(response["next_cursor"].is_string());
}

#[test]
fn pretty_and_limit_flags_are_applied_and_positional_args_join_with_spaces() {
    let dir = tempfile::tempdir().unwrap();
    let dict = build_fixture_dictionary(&dir);
    let output = riqi_command()
        .args(["convert", "--temporary", "--dictionary"])
        .arg(&dict)
        .args(["--limit", "2", "--pretty", "かき"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.lines().count() > 1);
    let response: Value = serde_json::from_str(&stdout).unwrap();
    let candidates = response["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0]["text"], "柿");
    assert_eq!(candidates[1]["text"], "牡蠣");

    let output = riqi_command()
        .args(["convert", "--temporary", "--dictionary"])
        .arg(&dict)
        .args(["か", "き"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        response["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["text"].as_str().unwrap().contains(' ')),
        "multiple positional args should join with a space: {response}"
    );
}

#[test]
fn repl_prints_plain_candidates_for_each_input_line() {
    let dir = tempfile::tempdir().unwrap();
    let dict = build_fixture_dictionary(&dir);
    let mut child = riqi_command()
        .args(["repl", "--temporary", "--dictionary"])
        .arg(&dict)
        .args(["--limit", "2"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all("かき\n\nカキ\n".as_bytes()).unwrap();
    }
    let output = child.wait_with_output().unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        stdout,
        "ja-Hira|ja > 柿\n牡蠣\nja-Hira|ja > ja-Hira|ja > 柿\n牡蠣\nja-Hira|ja > "
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn convert_without_temporary_uses_existing_server_socket() {
    let dir = tempfile::tempdir().unwrap();
    let dict = build_fixture_dictionary(&dir);
    let socket = dir.path().join("riqi.sock");
    let handle = start_server(ServerConfig {
        socket_path: socket.clone(),
        db_path: dir.path().join("riqi.db"),
        dictionary_path: dict,
        workers: 1,
    })
    .unwrap();

    let output = riqi_command()
        .args(["convert", "--socket"])
        .arg(&socket)
        .arg("かき")
        .output()
        .unwrap();
    drop(handle);

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["candidates"][0]["text"], "柿");
}

#[test]
fn serve_uses_systemd_socket_activation() {
    let dir = tempfile::tempdir().unwrap();
    let dict = build_fixture_dictionary(&dir);
    let socket = dir.path().join("riqi.sock");
    let db = dir.path().join("riqi.db");

    let listener = UnixListener::bind(&socket).unwrap();
    let before = std::fs::symlink_metadata(&socket).unwrap().ino();
    let listener_fd = listener.as_raw_fd();

    let mut command = Command::new("sh");
    command
        .arg("-c")
        .arg(
            r#"LISTEN_PID=$$ LISTEN_FDS=1 exec "$1" serve --socket "$2" --db "$3" --dictionary "$4""#,
        )
        .arg("sh")
        .arg(env!("CARGO_BIN_EXE_riqi"))
        .arg(&socket)
        .arg(&db)
        .arg(&dict)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: the closure only calls async-signal-safe functions between fork and exec.
    unsafe {
        command.pre_exec(move || {
            if listener_fd != 3 && libc::dup2(listener_fd, 3) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::fcntl(3, libc::F_SETFD, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command.spawn().unwrap();
    drop(listener);

    let output = riqi_command()
        .args(["convert", "--socket"])
        .arg(&socket)
        .arg("かき")
        .output()
        .unwrap();
    let after = std::fs::symlink_metadata(&socket).unwrap().ino();
    let still_running = child.try_wait().unwrap().is_none();
    let _ = child.kill();
    let _ = child.wait();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["candidates"][0]["text"], "柿");
    assert_eq!(
        before, after,
        "an activated server must leave the inherited socket path untouched"
    );
    assert!(
        still_running,
        "the socket-activated server should keep running"
    );
}

#[test]
fn api_errors_print_json_and_exit_one() {
    let dir = tempfile::tempdir().unwrap();
    let dict = build_fixture_dictionary(&dir);
    let output = riqi_command()
        .args(["convert", "--temporary", "--dictionary"])
        .arg(&dict)
        .arg("")
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["error"]["code"], "invalid_request");
}

#[test]
fn local_and_connection_errors_exit_two() {
    let dir = tempfile::tempdir().unwrap();
    let missing_dict = dir.path().join("missing");

    let output = riqi_command()
        .args(["convert", "--temporary", "--dictionary"])
        .arg(&missing_dict)
        .arg("かき")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("dictionary"));

    let missing_socket = dir.path().join("missing.sock");
    let output = riqi_command()
        .args(["convert", "--socket"])
        .arg(&missing_socket)
        .arg("かき")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("failed to connect"));

    let output = riqi_command()
        .args(["convert", "--temporary"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("usage"));
}
