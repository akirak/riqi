# Candidate pagination uses a self-contained cursor capped at 1000

## Status

Accepted — 2026-12-30

## Context

Conversion can produce more candidates than a client should fetch at once. Numeric offsets were rejected because they do not validate request continuity and allow forged deep offsets that force expensive recomputation.

The total reachable range needs a bound to keep deep N-best recomputation cost finite.

## Decision

Conversion responses return an opaque `next_cursor` bound to the conversion request inputs: `context_id`, body, effective languages, and surrounding text. Follow-up pages send it as `cursor`. Servers keep no pagination state, cursors survive restarts, and malformed or mismatched cursors return `invalid_cursor`.

The cursor is a signed token encoding its version, offset, and a hash of the request inputs. The signing secret is persisted in the database's `meta` table.

The total reachable range is capped at 1000 globally ordered best-first candidates. The final page is truncated and returns `next_cursor: null`.

## Consequences

- Pagination is stateless on the server and cursors remain valid across restarts with the same database. See [conversion](../src/conversion.md) and [server](../src/server.md).
- Changing request inputs, tampering with the cursor, or sending a malformed cursor is rejected with `invalid_cursor`. See [src/cursor.rs](../../src/cursor.rs) and [integration tests](../../tests/integration.rs).
- Each page recomputes conversion; the 1000-candidate cap bounds the reachable N-best depth, though recomputation cost still grows with page depth.
- Clients must send the same request inputs with the cursor; cursors cannot be reused across different bodies, contexts, languages, or surrounding text.
