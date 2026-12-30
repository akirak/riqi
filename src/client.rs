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

#[derive(Clone, Debug, Default)]
pub struct QueryOptions {
    pub source_language: Option<String>,
    pub target_language: Option<String>,
    pub before: Option<String>,
    pub after: Option<String>,
    pub limit: Option<usize>,
}

pub struct ConvertOptions {
    pub input: Vec<String>,
    pub query: QueryOptions,
    pub temporary: bool,
    pub dictionary: Option<PathBuf>,
    pub socket: Option<PathBuf>,
    pub pretty: bool,
}

pub struct ReplOptions {
    pub query: QueryOptions,
    pub temporary: bool,
    pub dictionary: Option<PathBuf>,
    pub socket: Option<PathBuf>,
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

struct Session {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
    context_id: String,
    _temp_resources: Option<TempServerResources>,
}

enum SessionConnect {
    Ready(Session),
    ApiError(Value),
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

fn open_connection(
    temporary: bool,
    dictionary: Option<&Path>,
    socket: Option<&Path>,
) -> Result<(UnixStream, Option<TempServerResources>)> {
    if temporary {
        let dictionary = resolve_dictionary(dictionary);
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
        let socket = resolve_socket(socket);
        let stream = UnixStream::connect(&socket)
            .with_context(|| format!("failed to connect to {}", socket.display()))?;
        Ok((stream, None))
    }
}

impl Session {
    fn connect(
        temporary: bool,
        dictionary: Option<&Path>,
        socket: Option<&Path>,
    ) -> Result<SessionConnect> {
        let (stream, temp_resources) = open_connection(temporary, dictionary, socket)?;
        let mut writer = stream
            .try_clone()
            .context("failed to clone connection stream")?;
        let mut reader = BufReader::new(stream);

        send_request(
            &mut writer,
            &json!({ "type": "init", "protocol_version": 1 }),
        )
        .context("failed to send init request")?;
        let init_response = read_response(&mut reader)?;
        if init_response.get("error").is_some() {
            return Ok(SessionConnect::ApiError(init_response));
        }
        let context_id = init_response
            .get("context_id")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("server returned an init response without context_id"))?
            .to_string();

        Ok(SessionConnect::Ready(Session {
            reader,
            writer,
            context_id,
            _temp_resources: temp_resources,
        }))
    }

    fn convert(&mut self, body: &str, query: &QueryOptions) -> Result<Value> {
        let mut request = json!({
            "type": "convert",
            "context_id": self.context_id,
            "body": body,
        });
        if let Some(source_language) = &query.source_language {
            request["source_language"] = json!(source_language);
        }
        if let Some(target_language) = &query.target_language {
            request["target_language"] = json!(target_language);
        }
        if query.before.is_some() || query.after.is_some() {
            request["surrounding_text"] = json!({
                "before": query.before.clone().unwrap_or_default(),
                "after": query.after.clone().unwrap_or_default(),
            });
        }
        if let Some(limit) = query.limit {
            request["limit"] = json!(limit);
        }

        send_request(&mut self.writer, &request)?;
        read_response(&mut self.reader)
    }
}

pub fn run_convert(options: &ConvertOptions) -> Result<ConvertResult> {
    let body = options.input.join(" ");
    let mut session = match Session::connect(
        options.temporary,
        options.dictionary.as_deref(),
        options.socket.as_deref(),
    )? {
        SessionConnect::Ready(session) => session,
        SessionConnect::ApiError(response) => return render_response(response, options.pretty),
    };
    let response = session.convert(&body, &options.query)?;
    render_response(response, options.pretty)
}

pub fn run_repl(options: &ReplOptions) -> Result<()> {
    let mut session = match Session::connect(
        options.temporary,
        options.dictionary.as_deref(),
        options.socket.as_deref(),
    )? {
        SessionConnect::Ready(session) => session,
        SessionConnect::ApiError(response) => bail!("server rejected init: {response}"),
    };

    let source_language = options
        .query
        .source_language
        .as_deref()
        .unwrap_or("ja-Hira");
    let target_language = options.query.target_language.as_deref().unwrap_or("ja");
    let prompt = format!("{source_language}|{target_language} > ");

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    let mut input = stdin.lock();
    let mut line = String::new();

    loop {
        output
            .write_all(prompt.as_bytes())
            .context("failed to write prompt")?;
        output.flush().context("failed to flush prompt")?;

        line.clear();
        let read = input.read_line(&mut line).context("failed to read input")?;
        if read == 0 {
            break;
        }
        let line = strip_line_ending(&line);
        if line.trim().is_empty() {
            continue;
        }

        let response = session.convert(line, &options.query)?;
        if let Some(error) = response.get("error") {
            let code = error.get("code").and_then(Value::as_str).unwrap_or("error");
            let message = error.get("message").and_then(Value::as_str).unwrap_or("");
            eprintln!("riqi: {code}: {message}");
            continue;
        }

        let candidates = response
            .get("candidates")
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("server returned a response without candidates"))?;
        for candidate in candidates {
            let text = candidate
                .get("text")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("server returned a candidate without text"))?;
            output
                .write_all(text.as_bytes())
                .context("failed to write candidate")?;
            output
                .write_all(b"\n")
                .context("failed to write candidate")?;
        }
        output.flush().context("failed to flush candidates")?;
    }

    Ok(())
}

fn strip_line_ending(line: &str) -> &str {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.strip_suffix('\r').unwrap_or(line)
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
