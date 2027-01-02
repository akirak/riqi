# Client protocol

Riqi server and clients speak version 1 of a newline-delimited JSON protocol over a UNIX domain socket. Each connection is one session, and requests run in strict lockstep: the client sends one JSON object followed by `\n` and reads one JSON response line before sending the next request. Pipelining is not supported.

If a request is not a newline-terminated line, or is not valid JSON, the server closes the connection without responding. A valid JSON request always receives one JSON response line, either a result object or an error object.

## Session lifecycle

1. Connect to the server's UNIX socket.
2. Send `init` as the first request. This binds the session to a context and returns its `context_id`.
3. Send `convert` and `set_description` requests using that context ID.
4. Close the connection to end the session. Contexts remain persisted in the server database.

Each connection has its own session object. Sending `init` again on an initialized session returns `invalid_request`.

## `init`

```json
{
  "type": "init",
  "protocol_version": 1,
  "parent_context_id": "optional-parent-context-id",
  "document_description": "optional text",
  "default_source_language": "ja-Hira",
  "default_target_language": "ja"
}
```

Fields:

- `type` — `"init"`.
- `protocol_version` — required integer. Only `1` is supported; another value returns `unsupported_protocol_version`.
- `parent_context_id` — optional string or `null`. When set, the new context forks from that context's current head. An unknown parent returns `unknown_context`.
- `document_description` — optional string or `null`. A string sets the description; `null` or an empty string clears it.
- `default_source_language`, `default_target_language` — optional string or `null`. Only `ja-Hira` and `ja` are currently supported, respectively; `null` or an empty string clears the default.

Response:

```json
{ "context_id": "019..." }
```

## `convert`

```json
{
  "type": "convert",
  "context_id": "019...",
  "body": "かき",
  "source_language": "optional override",
  "target_language": "optional override",
  "surrounding_text": { "before": "前の文", "after": "後の文" },
  "limit": 9,
  "cursor": "optional opaque token"
}
```

Fields:

- `type` — `"convert"`.
- `context_id` — required string and must match the session's bound context; otherwise `context_mismatch`.
- `body` — required non-empty string.
- `source_language`, `target_language` — optional strings (or `null` to omit). Effective languages are resolved in order: request override, context default, built-in default (`ja-Hira` and `ja`). The only supported pair is `ja-Hira` to `ja`.
- `surrounding_text` — optional object with `before` and/or `after` strings (or `null`). Missing sides are treated as empty strings. Surrounding text is ephemeral and never persisted.
- `limit` — optional integer at least 1; defaults to `10` and is capped at `100`.
- `cursor` — optional opaque string from a previous `next_cursor`, or `null`.

Response:

```json
{
  "candidates": [
    { "text": "カキ", "score": 3681 },
    { "text": "火器", "score": 4778 },
    {
      "text": "柿ABC",
      "score": 4000,
      "segments": [
        { "text": "柿", "source": "かき" },
        { "text": "ABC", "source": "ABC" }
      ]
    }
  ],
  "next_cursor": "opaque-token"
}
```

Each candidate has `text` (string), `score` (integer, lower is better), optionally `description` (string), and optionally `segments`. `segments` is present only when the candidate's `text` consists of multiple segments. It is an array of objects in left-to-right order, each with a required `text` string, a required `source` string, and an optional `description` string; segments have no `score`. Concatenating the segment `text` values reproduces the candidate's `text`, and concatenating the segment `source` values reproduces the request `body`. Single-segment candidates omit `segments`. `next_cursor` is a string when further candidates are available, or `null` on the last page. The total paginated range is capped at 1000 candidates. A cursor is bound to the request inputs (context ID, body, effective languages, and surrounding text); reusing it with different inputs or sending a malformed token returns `invalid_cursor`.

## `set_description`

```json
{
  "type": "set_description",
  "context_id": "019...",
  "description": "Text describing this document"
}
```

Fields:

- `context_id` — must match the session's bound context.
- `description` — string to set, or `null` (or an empty string) to clear.

Response:

```json
{ "ok": true }
```

The change is applied to the session's context head. Existing forked contexts keep their previous settings; later forks from this context inherit the updated description.

## Errors

An error response has this shape:

```json
{
  "error": {
    "code": "invalid_request",
    "message": "body must not be empty"
  }
}
```

Error codes:

| Code | Meaning |
| --- | --- |
| `invalid_request` | Malformed request, missing field, wrong type, or protocol misuse. |
| `unsupported_language` | Source or target language tag, or language pair, is not supported. |
| `unknown_context` | Referenced context or parent context does not exist. |
| `context_mismatch` | Request `context_id` does not match the session's bound context. |
| `unsupported_protocol_version` | `init` requested a protocol version other than `1`. |
| `conversion_failed` | Internal conversion or storage failure. |
| `invalid_cursor` | Cursor is malformed or does not match the request inputs. |
