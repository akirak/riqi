# NDJSON over a UNIX socket with one connection per session

## Status

Accepted — 2026-12-30

## Context

The server must be consumable by Emacs and other compatible editors with minimal client machinery. Emacs can parse newline-delimited JSON using its built-in JSON support, so a line-oriented text protocol avoids binary framing and request multiplexing complexity. HTTP and length-prefixed binary framing were rejected for those reasons.

The protocol carries a versioned init handshake, and requests run in strict lockstep without pipelining. A client sends one request and reads one response; no request IDs or interleaving are needed.

## Decision

The server speaks newline-delimited UTF-8 JSON over a UNIX domain socket. One connection is one session bound to one context.

The protocol version is 1. `init` requires an integer `protocol_version`; other values return `unsupported_protocol_version`, and a second `init` returns `invalid_request`. The request types are `init`, `convert`, and `set_description`; unknown types return `invalid_request`.

## Consequences

- Sessions are ephemeral in-memory state bound to a connection and holding only a `context_id`; contexts persist in storage while sessions end on disconnect. See [server](../src/server.md) and [protocol](../src/protocol.md).
- Framing violations (invalid JSON or a request not terminated by a newline) close the connection without a response. Domain and validation errors keep the connection open. See [integration tests](../../tests/integration.rs).
- The lockstep model rules out pipelining; a client that queues multiple requests must read one response per request.
- The Emacs client parses JSON lines with Emacs's built-in JSON support, and the CLI sends protocol version 1. See [CLI](../src/cli.md), [riqi-client.el](../../frontend/emacs/riqi-client.el), and [src/server.rs](../../src/server.rs).
