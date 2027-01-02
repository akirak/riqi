---
status: accepted
date: 2026-12-30
---

# NDJSON over a UNIX socket with one connection per session

The server speaks newline-delimited UTF-8 JSON over a UNIX domain socket with a versioned init handshake; one connection is one session bound to one context, and requests run in strict lockstep without pipelining. Rejected HTTP and length-prefixed binary framing because Emacs and compatible clients can parse JSON lines with built-in JSON support, while avoiding request-multiplexing complexity.
