# Emacs frontend keeps one long-lived session per buffer

## Status

Accepted — 2026-12-30

## Context

Emacs buffers need per-document conversion settings. One global Emacs session and context cannot scope settings per document, while a fresh session and context per conversion proliferates contexts and loses head continuity.

No file-to-context registry is maintained, so two buffers visiting the same file get separate contexts.

## Decision

The Emacs frontend keeps one lazily opened session per buffer, bound to one context per buffer. Requests reuse that session and context while it is live.

When a session drops, the frontend reconnects by initializing a new session that forks from the buffer's last context ID. Killing the buffer closes the session while the context remains persisted by the server.

## Consequences

- Per-buffer contexts isolate conversion settings per document, and reconnecting preserves continuity by forking from the last context head. See [emacs](../src/emacs.md).
- Killing a buffer leaves its context in server storage; because there is no context deletion protocol, contexts accumulate.
- If the server no longer knows the buffer's old context, the frontend retries with a fresh context while carrying the buffer's document description.
- Two buffers visiting the same file maintain independent contexts. See [riqi.el](../../frontend/emacs/riqi.el) and [riqi-client.el](../../frontend/emacs/riqi-client.el).
