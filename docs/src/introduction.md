# Riqi

Riqi (Rì Qǐ; 日企) is an offline kana-kanji conversion server for Japanese input. It converts hiragana input into kanji candidates using a kana-keyed dictionary built from IPADIC.

The project has two user-facing parts:

- The `riqi` server, which loads the dictionary, stores document contexts in SQLite, and serves conversion requests over a local UNIX domain socket.
- The Emacs frontend in `frontend/emacs`, which decodes romaji input and asks a running server for conversion candidates.

The same server protocol can be used by editors and other compatible clients. Everything runs locally; no network service is required after installation.

## What is included

- `riqi serve` — run the conversion server.
- `riqi convert` and `riqi repl` — try conversion or integrate it into scripts.
- `riqi build-dictionary` — transform an unpacked IPADIC source directory into a kana-keyed dictionary.
- `riqi completions` — generate shell completion scripts.
- An Emacs minor mode and input methods (`riqi-mode`, `japanese-riqi`, and `japanese-riqi-katakana`).
- A Nix flake with the package, a prebuilt dictionary derivation, and a Home Manager module for a per-user service.

## Where to go next

- [Getting started](getting-started.md) walks through building the dictionary, starting the server, and converting your first body of text.
- [Emacs frontend](emacs.md) explains how to enable Japanese input in Emacs.
- [Client protocol](protocol.md) documents the protocol for editor and client authors.
