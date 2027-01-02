# Server

`riqi serve` is the long-running conversion server. It serves the newline-delimited JSON protocol described in [Client protocol](protocol.md) on a UNIX domain socket and persists contexts in a SQLite database.

## Command options

```text
riqi serve [OPTIONS]

--socket <SOCKET>          UNIX socket to listen on [env: RIQI_SOCKET] [default: /run/riqi/riqi.sock]
--db <DB>                  SQLite database path [env: RIQI_DB] [default: /var/lib/riqi/riqi.db]
--dictionary <DICTIONARY>  Kana-keyed dictionary directory [env: RIQI_DICTIONARY] [default: /var/lib/riqi/dictionary]
--workers <WORKERS>        Number of conversion workers [env: RIQI_WORKERS]
```

`--workers` must be a positive integer. When omitted, the server uses `min(available_parallelism, 8)` conversion worker threads. The conversion pool loads the dictionary once and handles conversion requests from all client sessions.

The default paths are intended for a system service. A regular user should pass paths in a writable directory, for example under `$XDG_RUNTIME_DIR` and `$XDG_STATE_HOME`, or use the [Home Manager module](home-manager.md), which configures them automatically.

## Startup behavior

Before accepting connections, `riqi serve`:

1. Creates parent directories for the database path when they do not exist.
2. Opens the SQLite database in WAL mode and creates or validates the schema (`meta`, `changes`, `contexts`). A cursor-signing secret is stored in `meta` on first use and reused across restarts.
3. Loads the dictionary from `--dictionary` and starts the conversion worker threads.
4. Obtains the listening socket. When started by systemd with `LISTEN_PID` matching the process and one descriptor in `LISTEN_FDS`, it uses the inherited socket and leaves the socket path untouched. Otherwise, it creates the socket parent directory when missing, removes a stale socket file (any other existing non-socket path is an error), binds the socket, and sets its permissions to `0660`.
5. Starts accepting connections.

The process runs in the foreground and writes connection or conversion errors to standard error. Use a service manager such as systemd (or the Home Manager module) to supervise it.

For a shared multi-user deployment, run the service under a dedicated system user that owns both the SQLite database and the socket; group access to the socket is controlled by the `0660` mode. The Home Manager module instead runs one service per user and isolates each user's socket and database.

## State and lifetime

- **Sessions** exist only for the life of a client connection. Closing the connection ends the session.
- **Contexts** are stored in SQLite and survive server restarts. A context keeps its ID across restarts and holds a chain of immutable conversion setting changes.
- **Dictionary** data is loaded at startup; replace the dictionary directory and restart the server to pick up changes.
- **Pagination cursors** are self-contained and signed with the database's stored secret. They remain valid across restarts as long as the same database is used, while remaining bound to the original request fields.

## Example systemd user unit

A minimal user service can use systemd's runtime and state directory specifiers:

```ini
[Unit]
Description=riqi kana-kanji conversion server

[Service]
ExecStart=/usr/local/bin/riqi serve \
  --socket %t/riqi/riqi.sock \
  --db %h/.local/state/riqi/riqi.db \
  --dictionary %h/.local/share/riqi/dictionary
RuntimeDirectory=riqi
StateDirectory=riqi
Restart=on-failure

[Install]
WantedBy=default.target
```

With Nix, prefer the [Home Manager module](home-manager.md), which generates the socket and service units and the dictionary derivation. The module uses systemd socket activation, so the service receives the listening socket from `riqi.socket` instead of binding the path itself.
