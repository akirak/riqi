# How conversion works

Riqi converts one body of source text into a ranked list of candidate strings. The server keeps the conversion dictionary loaded in memory and runs conversions on a pool of worker threads.

## Input normalization

Before dictionary lookup, Riqi normalizes the body so katakana and half-width katakana fold to hiragana. This normalization applies only to the lookup keys:

- The Lindera tokenizer segments the normalized hiragana text.
- The dictionary was built with hiragana readings as its `surface` field, so tokens match the kana input.
- When rendering a candidate, each token uses the original kanji surface stored in the dictionary entry. Spans with no dictionary surface pass through the original body text, so non-kana text and unknown spans are preserved in place.

Because the lookup key is the reading rather than the written surface, kana input such as `かき` can produce both katakana and kanji candidates ordered by dictionary path cost.

## Candidates and scores

Each candidate has:

- `text` — the converted string.
- `score` — the raw path cost from the tokenizer; lower is better.
- `description` — an optional human-readable provenance note, omitted when absent.
- `segments` — present only when the candidate's `text` consists of multiple segments. It is an array of objects in left-to-right order, each with a required `text`, a required `source`, and an optional `description`, without a `score`. Concatenating the segment `text` values reproduces the candidate's `text`, and concatenating the segment `source` values reproduces the request `body`.

Riqi generates N-best paths and keeps unique candidate strings, ordered best-first. When two paths render the same candidate `text` with different segmentations, the lowest-cost path wins and its segmentation is reported. When a page is requested, the server computes enough candidates to know whether a further page exists.

A candidate segment is one rendered unit of the winning tokenizer path. A token with a dictionary surface renders as the kanji surface and keeps the body slice it was read from as its `source`; a token without one renders as the original body text, which is also its `source`. Contiguous pass-through text is merged into a single segment, and zero-length units are dropped, so a candidate made only of pass-through text has one segment and omits `segments`.

## Pagination

`convert` returns a page of candidates and an optional `next_cursor`:

- `limit` defaults to `10` and is capped at `100` per request.
- The total set reachable through cursors is capped at 1000 candidates globally ordered best-first.
- A cursor is self-contained and signed with a secret stored in the server's SQLite database. It encodes the page offset and a hash of the request inputs (`context_id`, body, effective languages, and surrounding text).
- Reusing a cursor with changed request inputs, or sending a malformed cursor, returns `invalid_cursor`.
- Cursors survive server restarts as long as the same database is used, and the server keeps no per-client pagination state.

## Contexts and settings

A context carries three conversion settings:

- `document_description` — free-form text describing the document.
- `default_source_language` — used when a conversion request omits `source_language`.
- `default_target_language` — used when a conversion request omits `target_language`.

A context is created by `init`, optionally forked from a parent context. Forking copies the parent's current head, so existing forks do not observe later changes to the parent; new forks from the parent inherit its latest head. `set_description` appends a change to the session's context and updates its head. Settings are stored as a chain of immutable change patches in SQLite and persist across server restarts.

The currently supported language pair is `ja-Hira` to `ja`. Requests that resolve to another pair fail with `unsupported_language`.

## Surrounding text and document description

Conversion requests may include optional `surrounding_text` before and after the body. It is ephemeral: it is never stored in SQLite and is only part of the cursor's request hash. It does not alter the candidate list computed for the body.

A context's document description is stored as part of its settings and can be updated with `set_description`. It does not affect conversion candidates in the current implementation; it is preserved in context state for clients.
