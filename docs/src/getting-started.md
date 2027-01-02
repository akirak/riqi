# Getting started

This page takes you from a source checkout to a first conversion. For Nix users, the quickest path is the flake package and the Home Manager module described in [Home Manager module](home-manager.md).

## Build the binary

Build the `riqi` binary with Cargo:

```sh
cargo build --release
```

The executable is `target/release/riqi`. With Nix installed, `nix build` builds the package and places the executable under `result/bin/riqi`.

## Prepare a dictionary

Riqi needs a kana-keyed dictionary directory. In a development checkout, the `just` recipe downloads a pinned IPADIC archive, builds the dictionary, and installs it in `.riqi/dictionary`:

```sh
just download-dictionary
```

`just download-dictionary` leaves the unpacked IPADIC source in `.riqi/ipadic` (including its `COPYING` file) and the built dictionary in `.riqi/dictionary`. To build from a directory you unpacked yourself:

```sh
riqi build-dictionary --source /path/to/mecab-ipadic-2.7.0-20250920 \
  --output ~/.local/share/riqi/dictionary
```

The output directory must be missing or empty. See [Dictionary](dictionary.md) for the expected input layout and license notes.

With Nix, `nix build .#dictionary` builds the dictionary from the pinned IPADIC source.

## Run the server

`riqi serve` runs in the foreground and listens on a UNIX domain socket. Pass paths explicitly when running it as a regular user:

```sh
riqi serve \
  --socket "$XDG_RUNTIME_DIR/riqi/riqi.sock" \
  --db "$XDG_STATE_HOME/riqi/riqi.db" \
  --dictionary "$HOME/.local/share/riqi/dictionary"
```

The server creates missing parent directories for the socket and database, removes a stale socket at the same path, creates the SQLite schema, and then serves connections until it is stopped. See [Server](server.md) for all options and environment variables.

## Convert a body

Connect to the running server:

```sh
riqi convert --socket "$XDG_RUNTIME_DIR/riqi/riqi.sock" かき
```

Or start an ephemeral server for one command, which is useful for testing without a background service:

```sh
riqi convert --temporary --dictionary .riqi/dictionary --pretty --limit 3 かき
```

The response is a JSON object containing `candidates` and `next_cursor`. The CLI reference explains the options and output format; [Emacs frontend](emacs.md) covers interactive input.

From a Cargo checkout, the same commands can run through `cargo run --` without installing the binary:

```sh
cargo run -- convert --temporary --dictionary .riqi/dictionary かき
cargo run -- convert --temporary --pretty --limit 3 --dictionary .riqi/dictionary かき
cargo run -- repl --temporary --dictionary .riqi/dictionary
```

## Run your first conversion interactively

With the development dictionary in place, the `just` recipes wrap the temporary-server mode:

```sh
just experiment かき
printf 'にほんご\nかき\n' | just repl
```

`just experiment` prints the JSON response and `just repl` starts an interactive plain-text REPL. To run the development server in the foreground using `.riqi/riqi.sock`, `.riqi/riqi.db`, and `.riqi/dictionary`:

```sh
just serve
```

## Next steps

- [Emacs frontend](emacs.md) — configure the input method and candidate UI.
- [Home Manager module](home-manager.md) — run the server as a systemd user service.
- [Command-line interface](cli.md) — convert, REPL, completions, and output details.
