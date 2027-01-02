use riqi::dictionary::build_kana_dictionary;
use riqi::server::{ServerConfig, ServerHandle, start_server};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini_ipadic")
}

struct TestServer {
    _handle: ServerHandle,
    socket: PathBuf,
    db: PathBuf,
    _dir: TempDir,
}

fn start_test_server() -> TestServer {
    let dir = tempfile::tempdir().unwrap();
    let dict_dir = dir.path().join("dict");
    build_kana_dictionary(&fixture_dir(), &dict_dir).expect("fixture dictionary builds");
    let socket = dir.path().join("riqi.sock");
    let db = dir.path().join("riqi.db");
    let handle = start_server(ServerConfig {
        socket_path: socket.clone(),
        db_path: db.clone(),
        dictionary_path: dict_dir,
        workers: 2,
    })
    .expect("server starts");
    TestServer {
        _handle: handle,
        socket,
        db,
        _dir: dir,
    }
}

struct Client {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
}

impl Client {
    fn connect(socket: &Path) -> Self {
        let stream = UnixStream::connect(socket).expect("connect to server");
        let reader = BufReader::new(stream.try_clone().unwrap());
        Self {
            reader,
            writer: stream,
        }
    }

    fn send_value(&mut self, value: &Value) -> Value {
        let mut line = serde_json::to_vec(value).unwrap();
        line.push(b'\n');
        self.writer.write_all(&line).unwrap();
        self.writer.flush().unwrap();
        self.read_response().expect("server keeps connection open")
    }

    fn read_response(&mut self) -> Option<Value> {
        let mut line = String::new();
        let n = self.reader.read_line(&mut line).unwrap();
        if n == 0 {
            None
        } else {
            Some(serde_json::from_str(&line).unwrap())
        }
    }

    fn init_scratch(&mut self) -> String {
        let response = self.send_value(&json!({
            "type": "init",
            "protocol_version": 1
        }));
        response["context_id"].as_str().unwrap().to_string()
    }

    fn convert(
        &mut self,
        context_id: &str,
        body: &str,
        limit: Option<usize>,
        cursor: Option<&str>,
    ) -> Value {
        let mut request = json!({
            "type": "convert",
            "context_id": context_id,
            "body": body,
        });
        if let Some(limit) = limit {
            request["limit"] = json!(limit);
        }
        if let Some(cursor) = cursor {
            request["cursor"] = json!(cursor);
        }
        self.send_value(&request)
    }
}

fn error_code(response: &Value) -> &str {
    response["error"]["code"]
        .as_str()
        .expect("error code present")
}

#[test]
fn end_to_end_init_convert_and_errors() {
    let server = start_test_server();
    let mut client = Client::connect(&server.socket);

    // Convert before init is invalid but keeps the connection open.
    let response = client.send_value(&json!({
        "type": "convert",
        "context_id": "x",
        "body": "かき"
    }));
    assert_eq!(error_code(&response), "invalid_request");

    let context_id = client.init_scratch();
    assert!(!context_id.is_empty());

    let response = client.send_value(&json!({
        "type": "init",
        "protocol_version": 1
    }));
    assert_eq!(error_code(&response), "invalid_request");

    let response = client.convert(&context_id, "かき", Some(3), None);
    let candidates = response["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 3);
    assert_eq!(candidates[0]["text"], "柿");
    assert_eq!(candidates[0]["score"], 1000);
    assert_eq!(candidates[1]["text"], "牡蠣");
    assert_eq!(candidates[2]["text"], "夏季");
    assert!(candidates.iter().all(|c| c.get("description").is_none()));
    assert!(candidates.iter().all(|c| c.get("segments").is_none()));
    assert!(response["next_cursor"].is_string());

    // Katakana and half-width katakana normalize to the same lookup key.
    let response = client.convert(&context_id, "カキ", Some(1), None);
    assert_eq!(response["candidates"][0]["text"], "柿");
    let response = client.convert(&context_id, "ｶｷ", Some(1), None);
    assert_eq!(response["candidates"][0]["text"], "柿");

    // Multi-token conversion.
    let response = client.convert(&context_id, "きょうはいいてんき", Some(5), None);
    let candidates = response["candidates"].as_array().unwrap();
    assert!(!candidates.is_empty());
    let joined: Vec<&str> = candidates
        .iter()
        .map(|c| c["text"].as_str().unwrap())
        .collect();
    assert!(joined.iter().any(|text| *text == "今日は良い天気"));
    let multi = candidates
        .iter()
        .find(|candidate| candidate["text"] == "今日は良い天気")
        .unwrap();
    let segments = multi["segments"].as_array().unwrap();
    let segment_texts: Vec<&str> = segments
        .iter()
        .map(|segment| segment["text"].as_str().unwrap())
        .collect();
    assert_eq!(segment_texts, ["今日", "は", "良い", "天気"]);
    let segment_sources: Vec<&str> = segments
        .iter()
        .map(|segment| segment["source"].as_str().unwrap())
        .collect();
    assert_eq!(segment_sources, ["きょう", "は", "いい", "てんき"]);
    assert_eq!(segment_sources.concat(), "きょうはいいてんき");
    assert!(
        segments.iter().all(|segment| {
            segment.get("score").is_none() && segment.get("description").is_none()
        })
    );

    // Unknown / non-convertible characters pass through.
    let response = client.convert(&context_id, "ABC", Some(5), None);
    assert_eq!(response["candidates"][0]["text"], "ABC");
    assert!(response["candidates"][0].get("segments").is_none());
    let response = client.convert(&context_id, "かきABC", Some(5), None);
    let candidate = &response["candidates"][0];
    assert_eq!(candidate["text"], "柿ABC");
    let segments = candidate["segments"].as_array().unwrap();
    let segment_texts: Vec<&str> = segments
        .iter()
        .map(|segment| segment["text"].as_str().unwrap())
        .collect();
    assert_eq!(segment_texts, ["柿", "ABC"]);
    let segment_sources: Vec<&str> = segments
        .iter()
        .map(|segment| segment["source"].as_str().unwrap())
        .collect();
    assert_eq!(segment_sources, ["かき", "ABC"]);
    assert!(
        segments.iter().all(|segment| {
            segment.get("score").is_none() && segment.get("description").is_none()
        })
    );
    let response = client.convert(&context_id, "カキABC", Some(1), None);
    let candidate = &response["candidates"][0];
    assert_eq!(candidate["text"], "柿ABC");
    assert_eq!(candidate["segments"][0]["source"], "カキ");
    assert_eq!(candidate["segments"][1]["source"], "ABC");

    // Invalid requests and domain errors keep the connection open.
    let response = client.send_value(&json!({
        "type": "convert",
        "context_id": context_id,
        "body": ""
    }));
    assert_eq!(error_code(&response), "invalid_request");

    let response = client.convert(&context_id, "かき", Some(0), None);
    assert_eq!(error_code(&response), "invalid_request");

    let response = client.send_value(&json!({
        "type": "convert",
        "context_id": context_id,
        "body": "かき",
        "source_language": "ja"
    }));
    assert_eq!(error_code(&response), "unsupported_language");

    let response = client.send_value(&json!({
        "type": "convert",
        "context_id": "wrong",
        "body": "かき"
    }));
    assert_eq!(error_code(&response), "context_mismatch");

    let response = client.send_value(&json!({
        "type": "set_description",
        "context_id": context_id,
        "description": "topic"
    }));
    assert_eq!(response["ok"], true);

    let response = client.send_value(&json!({
        "type": "set_description",
        "context_id": "wrong",
        "description": "topic"
    }));
    assert_eq!(error_code(&response), "context_mismatch");

    let response = client.send_value(&json!({
        "type": "set_description",
        "context_id": context_id,
        "description": null
    }));
    assert_eq!(response["ok"], true);

    // Malformed NDJSON is a framing violation and closes the connection.
    let mut raw = Client::connect(&server.socket);
    raw.writer.write_all(b"{not json\n").unwrap();
    raw.writer.flush().unwrap();
    assert!(raw.read_response().is_none());
}

#[test]
fn init_validation_and_unknown_parent() {
    let server = start_test_server();
    let mut client = Client::connect(&server.socket);

    let response = client.send_value(&json!({
        "type": "init",
        "protocol_version": 2
    }));
    assert_eq!(error_code(&response), "unsupported_protocol_version");

    let response = client.send_value(&json!({
        "type": "init",
        "protocol_version": 1,
        "default_source_language": "ja"
    }));
    assert_eq!(error_code(&response), "unsupported_language");

    let response = client.send_value(&json!({
        "type": "init",
        "protocol_version": 1,
        "default_target_language": "ja-Hira"
    }));
    assert_eq!(error_code(&response), "unsupported_language");

    let response = client.send_value(&json!({
        "type": "init",
        "protocol_version": 1,
        "parent_context_id": "missing"
    }));
    assert_eq!(error_code(&response), "unknown_context");

    // Connection still usable after failed init.
    let parent = client.init_scratch();
    assert!(!parent.is_empty());

    let mut child_client = Client::connect(&server.socket);
    let child = child_client.send_value(&json!({
        "type": "init",
        "protocol_version": 1,
        "parent_context_id": parent
    }))["context_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(parent, child);
    let response = child_client.send_value(&json!({
        "type": "set_description",
        "context_id": parent,
        "description": "wrong"
    }));
    assert_eq!(error_code(&response), "context_mismatch");
}

#[test]
fn cursor_pagination_traverses_global_best_first_order() {
    let server = start_test_server();
    let mut client = Client::connect(&server.socket);
    let context_id = client.init_scratch();

    let mut cursor: Option<String> = None;
    let mut all_texts = Vec::new();
    let mut all_scores = Vec::new();
    let mut pages = 0;

    loop {
        let response = client.convert(&context_id, "かき", Some(5), cursor.as_deref());
        let candidates = response["candidates"].as_array().unwrap();
        assert!(candidates.len() <= 5);
        for candidate in candidates {
            all_texts.push(candidate["text"].as_str().unwrap().to_string());
            all_scores.push(candidate["score"].as_i64().unwrap());
        }
        pages += 1;
        assert!(pages < 100);
        cursor = response["next_cursor"].as_str().map(str::to_string);
        if cursor.is_none() {
            break;
        }
    }

    let unique: HashSet<&String> = all_texts.iter().collect();
    assert_eq!(
        unique.len(),
        all_texts.len(),
        "candidate texts are deduplicated"
    );
    assert!(all_texts.len() >= 15);
    assert_eq!(all_texts[0], "柿");
    assert!(all_scores.windows(2).all(|w| w[0] <= w[1]));
    assert!(pages > 1);

    // Cursor rejected when the conversion request changes or is tampered.
    let first = client.convert(&context_id, "かき", Some(5), None);
    let next_cursor = first["next_cursor"].as_str().unwrap();
    let response = client.convert(&context_id, "かき", Some(5), Some("not-a-cursor"));
    assert_eq!(error_code(&response), "invalid_cursor");
    let response = client.send_value(&json!({
        "type": "convert",
        "context_id": context_id,
        "body": "きょう",
        "limit": 5,
        "cursor": next_cursor
    }));
    assert_eq!(error_code(&response), "invalid_cursor");

    let mut tampered = next_cursor.to_string();
    let replacement = if tampered.ends_with('A') { 'B' } else { 'A' };
    tampered.pop();
    tampered.push(replacement);
    let response = client.convert(&context_id, "かき", Some(5), Some(&tampered));
    assert_eq!(error_code(&response), "invalid_cursor");
}

fn start_server_with_custom_fixture(dir: TempDir, build: impl FnOnce(&Path)) -> TestServer {
    let source_dir = dir.path().join("source_ipadic");
    std::fs::create_dir_all(&source_dir).unwrap();
    for file in ["char.def", "unk.def", "matrix.def"] {
        std::fs::copy(fixture_dir().join(file), source_dir.join(file)).unwrap();
    }
    build(&source_dir);
    build_kana_dictionary(&source_dir, &dir.path().join("dict")).unwrap();
    let socket = dir.path().join("riqi.sock");
    let db = dir.path().join("riqi.db");
    let handle = start_server(ServerConfig {
        socket_path: socket.clone(),
        db_path: db.clone(),
        dictionary_path: dir.path().join("dict"),
        workers: 2,
    })
    .unwrap();
    TestServer {
        _handle: handle,
        socket,
        db,
        _dir: dir,
    }
}

#[test]
fn pagination_caps_at_1000_and_clamps_limit_to_100() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_server_with_custom_fixture(dir, |source| {
        let mut csv = String::new();
        let kanji = [
            "可", "珂", "禾", "迦", "架", "歌", "河", "荷", "菓", "華", "霞", "蚊",
        ];
        for (index, surface) in kanji.iter().enumerate() {
            let cost = 1000 + index * 10;
            csv.push_str(&format!(
                "{surface},0,0,{cost},名詞,一般,*,*,*,*,{surface},カ,カ\n"
            ));
            csv.push_str(&format!(
                "{surface},0,0,{cost},名詞,一般,*,*,*,*,{surface},キ,キ\n"
            ));
        }
        std::fs::write(source.join("words.csv"), csv).unwrap();
    });
    let mut client = Client::connect(&server.socket);
    let context_id = client.init_scratch();

    let mut cursor: Option<String> = None;
    let mut total = 0usize;
    let mut unique = HashSet::new();
    let mut first_page = true;
    loop {
        let limit = if first_page { Some(150) } else { Some(100) };
        let response = client.convert(&context_id, "かきか", limit, cursor.as_deref());
        if first_page {
            assert_eq!(response["candidates"].as_array().unwrap().len(), 100);
            first_page = false;
        }
        for candidate in response["candidates"].as_array().unwrap() {
            let text = candidate["text"].as_str().unwrap().to_string();
            assert!(unique.insert(text), "candidate texts must be unique");
            total += 1;
        }
        cursor = response["next_cursor"].as_str().map(str::to_string);
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(total, 1000);
}

#[test]
fn set_description_is_stored_on_the_same_context() {
    let server = start_test_server();
    let mut client = Client::connect(&server.socket);
    let context_id = client.init_scratch();

    let response = client.send_value(&json!({
        "type": "set_description",
        "context_id": context_id,
        "description": "my document"
    }));
    assert_eq!(response["ok"], true);

    let store = riqi::context::Store::open(&server.db).unwrap();
    let settings = store.settings_for_context(&context_id).unwrap();
    assert_eq!(
        settings.document_description.as_deref(),
        Some("my document")
    );

    let response = client.send_value(&json!({
        "type": "set_description",
        "context_id": context_id,
        "description": null
    }));
    assert_eq!(response["ok"], true);
    let settings = store.settings_for_context(&context_id).unwrap();
    assert_eq!(settings.document_description, None);
}
