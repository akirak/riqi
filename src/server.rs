use crate::context::{ChangeValue, SettingsPatch, Store, UnknownContext};
use crate::converter::{Candidate, KanaConverter};
use crate::cursor::{CursorCodec, MAX_TOTAL_CANDIDATES};
use crate::error::{ApiError, ErrorCode};
use anyhow::{Context, anyhow};
use serde_json::{Map, Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::{FromRawFd, RawFd};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener as StdUnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

const PROTOCOL_VERSION: i64 = 1;
const DEFAULT_LIMIT: usize = 10;
const MAX_LIMIT: usize = 100;
const DEFAULT_SOURCE_LANGUAGE: &str = "ja-Hira";
const DEFAULT_TARGET_LANGUAGE: &str = "ja";
const SD_LISTEN_FDS_START: RawFd = 3;

pub struct ServerConfig {
    pub socket_path: PathBuf,
    pub db_path: PathBuf,
    pub dictionary_path: PathBuf,
    pub workers: usize,
}

struct ConversionJob {
    body: String,
    need: usize,
    reply: Sender<anyhow::Result<Vec<Candidate>>>,
}

struct ConversionPool {
    sender: Sender<ConversionJob>,
}

impl ConversionPool {
    fn new(converter: KanaConverter, workers: usize) -> Self {
        let (sender, receiver) = mpsc::channel::<ConversionJob>();
        let receiver = Arc::new(Mutex::new(receiver));
        for _ in 0..workers.max(1) {
            let receiver = Arc::clone(&receiver);
            let converter = converter.clone();
            thread::spawn(move || {
                loop {
                    let job = {
                        let guard = receiver.lock().expect("conversion receiver poisoned");
                        guard.recv()
                    };
                    let Ok(job) = job else {
                        break;
                    };
                    let result = converter.convert(&job.body, job.need);
                    let _ = job.reply.send(result);
                }
            });
        }
        Self { sender }
    }

    fn convert(&self, body: String, need: usize) -> anyhow::Result<Vec<Candidate>> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.sender
            .send(ConversionJob {
                body,
                need,
                reply: reply_tx,
            })
            .map_err(|_| anyhow!("conversion pool is unavailable"))?;
        reply_rx
            .recv()
            .map_err(|_| anyhow!("conversion worker dropped its reply"))?
    }
}

struct AppState {
    store: Arc<Store>,
    cursor: CursorCodec,
    pool: ConversionPool,
}

struct Session {
    context_id: Option<String>,
}

pub struct ServerHandle {
    pub socket_path: PathBuf,
    shutdown: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = UnixStream::connect(&self.socket_path);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn systemd_listener() -> anyhow::Result<Option<StdUnixListener>> {
    let listen_pid = match std::env::var("LISTEN_PID") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => return Ok(None),
        Err(err) => return Err(err).context("failed to read LISTEN_PID"),
    };
    let listen_fds = match std::env::var("LISTEN_FDS") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => return Ok(None),
        Err(err) => return Err(err).context("failed to read LISTEN_FDS"),
    };
    let pid: u32 = listen_pid.parse().context("invalid LISTEN_PID")?;
    if pid != std::process::id() {
        return Ok(None);
    }
    let count: usize = listen_fds.parse().context("invalid LISTEN_FDS")?;
    if count == 0 {
        return Ok(None);
    }
    if count != 1 {
        anyhow::bail!("expected exactly one socket activation descriptor, got {count}");
    }

    // SAFETY: LISTEN_PID matched this process and LISTEN_FDS reported one
    // descriptor, which systemd passes starting at file descriptor 3.
    let listener = unsafe { StdUnixListener::from_raw_fd(SD_LISTEN_FDS_START) };
    listener
        .set_nonblocking(false)
        .context("failed to configure socket activation listener")?;
    Ok(Some(listener))
}

fn prepare_server(config: &ServerConfig) -> anyhow::Result<(StdUnixListener, Arc<AppState>)> {
    if let Some(parent) = config.db_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).with_context(|| {
                format!("failed to create database directory {}", parent.display())
            })?;
        }
    }

    let store = Arc::new(Store::open(&config.db_path)?);
    let converter = KanaConverter::from_directory(&config.dictionary_path)?;
    let pool = ConversionPool::new(converter, config.workers.max(1));
    let cursor = CursorCodec::new(store.cursor_secret());

    let listener = match systemd_listener()? {
        Some(listener) => listener,
        None => {
            if let Some(parent) = config.socket_path.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).with_context(|| {
                        format!("failed to create socket directory {}", parent.display())
                    })?;
                }
            }

            match fs::symlink_metadata(&config.socket_path) {
                Ok(meta) if meta.file_type().is_socket() => {
                    fs::remove_file(&config.socket_path)
                        .context("failed to remove stale socket")?;
                }
                Ok(_) => {
                    return Err(anyhow!(
                        "socket path exists and is not a socket: {}",
                        config.socket_path.display()
                    ));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e).context("failed to inspect socket path"),
            }

            let listener = StdUnixListener::bind(&config.socket_path).with_context(|| {
                format!("failed to bind socket {}", config.socket_path.display())
            })?;
            fs::set_permissions(&config.socket_path, fs::Permissions::from_mode(0o660))
                .context("failed to set socket permissions")?;
            listener
        }
    };

    let state = Arc::new(AppState {
        store,
        cursor,
        pool,
    });
    Ok((listener, state))
}

fn accept_loop(listener: StdUnixListener, state: Arc<AppState>, shutdown: Arc<AtomicBool>) {
    for stream in listener.incoming() {
        if shutdown.load(Ordering::SeqCst) {
            break;
        }
        match stream {
            Ok(stream) => {
                let state = Arc::clone(&state);
                thread::spawn(move || {
                    if let Err(err) = handle_connection(stream, state) {
                        eprintln!("riqi: connection error: {err:#}");
                    }
                });
            }
            Err(err) => {
                if shutdown.load(Ordering::SeqCst) {
                    break;
                }
                eprintln!("riqi: accept error: {err}");
            }
        }
    }
}

pub fn start_server(config: ServerConfig) -> anyhow::Result<ServerHandle> {
    let (listener, state) = prepare_server(&config)?;
    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_thread = Arc::clone(&shutdown);
    let join = thread::spawn(move || accept_loop(listener, state, shutdown_thread));
    Ok(ServerHandle {
        socket_path: config.socket_path,
        shutdown,
        join: Some(join),
    })
}

pub fn serve(config: ServerConfig) -> anyhow::Result<()> {
    let (listener, state) = prepare_server(&config)?;
    accept_loop(listener, state, Arc::new(AtomicBool::new(false)));
    Ok(())
}

fn handle_connection(stream: UnixStream, state: Arc<AppState>) -> anyhow::Result<()> {
    let read_stream = stream
        .try_clone()
        .context("failed to clone connection stream")?;
    let mut reader = BufReader::new(read_stream);
    let mut writer = stream;
    let mut session = Session { context_id: None };
    let mut line = String::new();

    loop {
        line.clear();
        let read = reader
            .read_line(&mut line)
            .context("failed to read request")?;
        if read == 0 {
            break;
        }
        if !line.ends_with('\n') {
            // Malformed NDJSON framing: close without responding.
            break;
        }
        let message: Value = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(_) => break,
        };

        let response = match handle_message(&state, &mut session, &message) {
            Ok(value) => value,
            Err(err) => err.to_json(),
        };
        let mut encoded = serde_json::to_vec(&response).context("failed to encode response")?;
        encoded.push(b'\n');
        writer
            .write_all(&encoded)
            .context("failed to write response")?;
        writer.flush().ok();
    }
    Ok(())
}

fn handle_message(
    state: &AppState,
    session: &mut Session,
    message: &Value,
) -> Result<Value, ApiError> {
    let object = message
        .as_object()
        .ok_or_else(|| ApiError::invalid_request("request must be a JSON object"))?;
    let message_type = object
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::invalid_request("request type must be a string"))?;

    match message_type {
        "init" => handle_init(state, session, object),
        "convert" => handle_convert(state, session, object),
        "set_description" => handle_set_description(state, session, object),
        _ => Err(ApiError::invalid_request(format!(
            "unknown request type: {message_type}"
        ))),
    }
}

fn handle_init(
    state: &AppState,
    session: &mut Session,
    object: &Map<String, Value>,
) -> Result<Value, ApiError> {
    if session.context_id.is_some() {
        return Err(ApiError::invalid_request("session is already initialized"));
    }

    let version_value = object
        .get("protocol_version")
        .ok_or_else(|| ApiError::invalid_request("protocol_version is required"))?;
    let version = version_value
        .as_i64()
        .ok_or_else(|| ApiError::invalid_request("protocol_version must be an integer"))?;
    if version != PROTOCOL_VERSION {
        return Err(ApiError::new(
            ErrorCode::UnsupportedProtocolVersion,
            format!("unsupported protocol version {version}"),
        ));
    }

    let parent_context_id = match object.get("parent_context_id") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => Some(value.clone()),
        _ => {
            return Err(ApiError::invalid_request(
                "parent_context_id must be a string or null",
            ));
        }
    };

    let document_description = parse_init_change(object, "document_description")?;
    let default_source_language = parse_init_change(object, "default_source_language")?;
    let default_target_language = parse_init_change(object, "default_target_language")?;

    if let Some(ChangeValue::Set(tag)) = &default_source_language {
        if !is_supported_source_language(tag) {
            return Err(ApiError::new(
                ErrorCode::UnsupportedLanguage,
                format!("unsupported source language: {tag}"),
            ));
        }
    }
    if let Some(ChangeValue::Set(tag)) = &default_target_language {
        if !is_supported_target_language(tag) {
            return Err(ApiError::new(
                ErrorCode::UnsupportedLanguage,
                format!("unsupported target language: {tag}"),
            ));
        }
    }

    let patch = SettingsPatch {
        document_description,
        default_source_language,
        default_target_language,
    };
    let context_id = state
        .store
        .create_context(parent_context_id.as_deref(), patch)
        .map_err(map_store_error)?;
    session.context_id = Some(context_id.clone());
    Ok(json!({ "context_id": context_id }))
}

fn handle_set_description(
    state: &AppState,
    session: &mut Session,
    object: &Map<String, Value>,
) -> Result<Value, ApiError> {
    let session_context = require_initialized(session)?;
    let context_id = require_string(object, "context_id")?;
    check_context_id(&context_id, session_context)?;

    let description = object
        .get("description")
        .ok_or_else(|| ApiError::invalid_request("description is required"))?;
    let change = match description {
        Value::Null => ChangeValue::Clear,
        Value::String(value) if value.is_empty() => ChangeValue::Clear,
        Value::String(value) => ChangeValue::Set(value.clone()),
        _ => {
            return Err(ApiError::invalid_request(
                "description must be a string or null",
            ));
        }
    };

    state
        .store
        .set_document_description(session_context, change)
        .map_err(map_store_error)?;
    Ok(json!({ "ok": true }))
}

fn handle_convert(
    state: &AppState,
    session: &mut Session,
    object: &Map<String, Value>,
) -> Result<Value, ApiError> {
    let session_context = require_initialized(session)?;
    let context_id = require_string(object, "context_id")?;
    check_context_id(&context_id, session_context)?;

    let body = require_string(object, "body")?;
    if body.is_empty() {
        return Err(ApiError::invalid_request("body must not be empty"));
    }

    let requested_source = optional_language(object, "source_language")?;
    let requested_target = optional_language(object, "target_language")?;
    let (before, after) = parse_surrounding(object.get("surrounding_text"))?;
    let limit = parse_limit(object.get("limit"))?.min(MAX_LIMIT);
    let cursor_token = parse_cursor(object.get("cursor"))?;

    let settings = state
        .store
        .settings_for_context(session_context)
        .map_err(map_store_error)?;
    let source_language = requested_source
        .or(settings.default_source_language)
        .unwrap_or_else(|| DEFAULT_SOURCE_LANGUAGE.to_string());
    let target_language = requested_target
        .or(settings.default_target_language)
        .unwrap_or_else(|| DEFAULT_TARGET_LANGUAGE.to_string());

    if !is_supported_pair(&source_language, &target_language) {
        return Err(ApiError::new(
            ErrorCode::UnsupportedLanguage,
            format!("unsupported language pair: {source_language} -> {target_language}"),
        ));
    }

    let request_hash = CursorCodec::hash_request(&[
        session_context,
        &body,
        &source_language,
        &target_language,
        &before,
        &after,
    ]);
    let offset = match cursor_token {
        Some(token) => state.cursor.decode(&token, &request_hash).map_err(|_| {
            ApiError::new(
                ErrorCode::InvalidCursor,
                "cursor is malformed or does not match this request",
            )
        })?,
        None => 0,
    };

    let page_end = offset.saturating_add(limit).min(MAX_TOTAL_CANDIDATES);
    let need = if page_end < MAX_TOTAL_CANDIDATES {
        page_end + 1
    } else {
        MAX_TOTAL_CANDIDATES
    };
    let all = state.pool.convert(body.to_string(), need).map_err(|err| {
        eprintln!("riqi: conversion failed: {err:#}");
        ApiError::new(ErrorCode::ConversionFailed, "conversion failed")
    })?;

    let start = offset.min(all.len());
    let end = page_end.min(all.len());
    let candidates = all[start..end].to_vec();
    let next_cursor = if page_end < MAX_TOTAL_CANDIDATES && all.len() > page_end {
        Some(state.cursor.encode(page_end, &request_hash))
    } else {
        None
    };

    Ok(json!({
        "candidates": candidates,
        "next_cursor": next_cursor,
    }))
}

fn require_initialized(session: &Session) -> Result<&str, ApiError> {
    session
        .context_id
        .as_deref()
        .ok_or_else(|| ApiError::invalid_request("session is not initialized"))
}

fn require_string<'a>(object: &'a Map<String, Value>, key: &str) -> Result<&'a str, ApiError> {
    object
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::invalid_request(format!("{key} must be a string")))
}

fn check_context_id(context_id: &str, session_context: &str) -> Result<(), ApiError> {
    if context_id != session_context {
        return Err(ApiError::new(
            ErrorCode::ContextMismatch,
            "context_id does not match the session's bound context",
        ));
    }
    Ok(())
}

fn parse_init_change(
    object: &Map<String, Value>,
    key: &str,
) -> Result<Option<ChangeValue>, ApiError> {
    match object.get(key) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(ChangeValue::Clear)),
        Some(Value::String(value)) if value.is_empty() => Ok(Some(ChangeValue::Clear)),
        Some(Value::String(value)) => Ok(Some(ChangeValue::Set(value.clone()))),
        _ => Err(ApiError::invalid_request(format!(
            "{key} must be a string or null"
        ))),
    }
}

fn optional_language(object: &Map<String, Value>, key: &str) -> Result<Option<String>, ApiError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        _ => Err(ApiError::invalid_request(format!(
            "{key} must be a string or null"
        ))),
    }
}

fn parse_surrounding(value: Option<&Value>) -> Result<(String, String), ApiError> {
    match value {
        None | Some(Value::Null) => Ok((String::new(), String::new())),
        Some(Value::Object(map)) => {
            let before = parse_surrounding_side(map.get("before"), "surrounding_text.before")?;
            let after = parse_surrounding_side(map.get("after"), "surrounding_text.after")?;
            Ok((before, after))
        }
        _ => Err(ApiError::invalid_request(
            "surrounding_text must be an object with before/after strings",
        )),
    }
}

fn parse_surrounding_side(value: Option<&Value>, name: &str) -> Result<String, ApiError> {
    match value {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(value)) => Ok(value.clone()),
        _ => Err(ApiError::invalid_request(format!(
            "{name} must be a string"
        ))),
    }
}

fn parse_limit(value: Option<&Value>) -> Result<usize, ApiError> {
    match value {
        None | Some(Value::Null) => Ok(DEFAULT_LIMIT),
        Some(Value::Number(number)) => {
            let value = number
                .as_i64()
                .ok_or_else(|| ApiError::invalid_request("limit must be an integer"))?;
            if value < 1 {
                return Err(ApiError::invalid_request("limit must be at least 1"));
            }
            Ok(usize::try_from(value).unwrap_or(usize::MAX))
        }
        _ => Err(ApiError::invalid_request("limit must be an integer")),
    }
}

fn parse_cursor(value: Option<&Value>) -> Result<Option<String>, ApiError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        _ => Err(ApiError::invalid_request("cursor must be a string or null")),
    }
}

fn is_supported_source_language(language: &str) -> bool {
    language == DEFAULT_SOURCE_LANGUAGE
}

fn is_supported_target_language(language: &str) -> bool {
    language == DEFAULT_TARGET_LANGUAGE
}

fn is_supported_pair(source: &str, target: &str) -> bool {
    is_supported_source_language(source) && is_supported_target_language(target)
}

fn map_store_error(err: anyhow::Error) -> ApiError {
    if err.downcast_ref::<UnknownContext>().is_some() {
        ApiError::new(ErrorCode::UnknownContext, "unknown context")
    } else {
        eprintln!("riqi: storage error: {err:#}");
        ApiError::new(ErrorCode::ConversionFailed, "internal storage error")
    }
}
