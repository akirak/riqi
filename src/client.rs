use crate::server::{ServerConfig, ServerHandle, start_server};
use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use std::env;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

pub const DEFAULT_SOCKET_PATH: &str = "/run/riqi/riqi.sock";
pub const DEFAULT_DICTIONARY_PATH: &str = "/var/lib/riqi/dictionary";

pub struct ConvertOptions {
    pub input: Vec<String>,
    pub source_language: Option<String>,
    pub target_language: Option<String>,
    pub before: Option<String>,
    pub after: Option<String>,
    pub limit: Option<usize>,
    pub temporary: bool,
    pub dictionary: Option<PathBuf>,
    pub socket: Option<PathBuf>,
    pub pretty: bool,
}

pub struct ConvertResult {
    pub output: String,
    pub api_error: bool,
}

struct TempServerResources {
    // Declared before the directory so the server shuts down before the temp dir is removed.
    _handle: ServerHandle,
    _dir: TempDir,
}

fn resolve_dictionary(explicit: Option<&Path>) -> PathBuf {
    if let Some(path) = explicit {
        return path.to_path_buf();
    }
    match env::var("RIQI_DICTIONARY") {
        Ok(value) if !value.is_empty() => PathBuf::from(value),
        _ => PathBuf::from(DEFAULT_DICTIONARY_PATH),
    }
}

fn resolve_socket(explicit: Option<&Path>) -> PathBuf {
    if let Some(path) = explicit {
        return path.to_path_buf();
    }
    match env::var("RIQI_SOCKET") {
        Ok(value) if !value.is_empty() => PathBuf::from(value),
        _ => PathBuf::from(DEFAULT_SOCKET_PATH),
    }
}

fn open_connection(options: &ConvertOptions) -> Result<(UnixStream, Option<TempServerResources>)> {
    if options.temporary {
        let dictionary = resolve_dictionary(options.dictionary.as_deref());
        if !dictionary.is_dir() {
            bail!(
                "dictionary directory does not exist: {}",
                dictionary.display()
            );
        }

        let dir = tempfile::tempdir().context("failed to create temporary directory")?;
        let socket_path = dir.path().join("riqi.sock");
        let db_path = dir.path().join("riqi.db");
        let handle = start_server(ServerConfig {
            socket_path: socket_path.clone(),
            db_path,
            dictionary_path: dictionary,
            workers: 1,
        })?;
        let stream = UnixStream::connect(&socket_path).with_context(|| {
            format!(
                "failed to connect to ephemeral server {}",
                socket_path.display()
            )
        })?;
        Ok((
            stream,
            Some(TempServerResources {
                _handle: handle,
                _dir: dir,
            }),
        ))
    } else {
        let socket = resolve_socket(options.socket.as_deref());
        let stream = UnixStream::connect(&socket)
            .with_context(|| format!("failed to connect to {}", socket.display()))?;
        Ok((stream, None))
    }
}

pub fn run_convert(options: &ConvertOptions) -> Result<ConvertResult> {
    let body = options.input.join(" ");
    let (stream, _temp_resources) = open_connection(options)?;
    let writer_stream = stream
        .try_clone()
        .context("failed to clone connection stream")?;
    let mut reader = BufReader::new(stream);
    let mut writer = writer_stream;

    send_request(
        &mut writer,
        &json!({ "type": "init", "protocol_version": 1 }),
    )?;
    let init_response = read_response(&mut reader)?;
    if init_response.get("error").is_some() {
        return render_response(init_response, options.pretty);
    }
    let context_id = init_response
        .get("context_id")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("server returned an init response without context_id"))?
        .to_string();

    let mut request = json!({
        "type": "convert",
        "context_id": context_id,
        "body": body,
    });
    if let Some(source_language) = &options.source_language {
        request["source_language"] = json!(source_language);
    }
    if let Some(target_language) = &options.target_language {
        request["target_language"] = json!(target_language);
    }
    if options.before.is_some() || options.after.is_some() {
        request["surrounding_text"] = json!({
            "before": options.before.clone().unwrap_or_default(),
            "after": options.after.clone().unwrap_or_default(),
        });
    }
    if let Some(limit) = options.limit {
        request["limit"] = json!(limit);
    }

    send_request(&mut writer, &request)?;
    let response = read_response(&mut reader)?;
    render_response(response, options.pretty)
}

fn send_request(writer: &mut UnixStream, request: &Value) -> Result<()> {
    let mut line = serde_json::to_vec(request).context("failed to encode request")?;
    line.push(b'\n');
    writer.write_all(&line).context("failed to write request")?;
    writer.flush().context("failed to flush request")
}

fn read_response(reader: &mut BufReader<UnixStream>) -> Result<Value> {
    let mut line = String::new();
    let read = reader
        .read_line(&mut line)
        .context("failed to read response")?;
    if read == 0 {
        bail!("server closed the connection without responding");
    }
    serde_json::from_str(&line).context("server returned invalid JSON")
}

fn render_response(response: Value, pretty: bool) -> Result<ConvertResult> {
    let api_error = response.get("error").is_some();
    let output = if pretty {
        serde_json::to_string_pretty(&response).context("failed to encode response")?
    } else {
        serde_json::to_string(&response).context("failed to encode response")?
    };
    Ok(ConvertResult { output, api_error })
}
