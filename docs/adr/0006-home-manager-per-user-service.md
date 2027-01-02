# Home-manager module runs a per-user riqi service

## Status

Accepted — 2026-12-30

## Context

Home-manager operates as a normal user and cannot own a dedicated system user or group-gated socket. This deviates from [ADR 0002](0002-shared-service-sqlite.md)'s dedicated service user for the shared deployment.

The dedicated-user system service remains the multi-user path; a per-user service is needed for single-user home-manager setups.

## Decision

The flake exports a home-manager module that runs one `riqi` server per user under `systemd --user`, with its socket in `$XDG_RUNTIME_DIR` and its SQLite database in `$XDG_STATE_HOME`.

The module generates a socket-activated user socket (`%t/riqi/riqi.sock`, mode `0660`) and a user service that requires the socket, restarts on failure, and uses `StateDirectory=riqi`. Its options configure the package, socket path, database path, dictionary, and worker count.

## Consequences

- Per-user servers isolate contexts and sessions per user and require no root privileges. See [home-manager](../src/home-manager.md).
- Socket and database default to `$XDG_RUNTIME_DIR/riqi/riqi.sock` and `$XDG_STATE_HOME/riqi/riqi.db`. See [nix/home-manager.nix](../../nix/home-manager.nix).
- The module deviates from ADR 0002's dedicated-user design; the dedicated-user system service remains the multi-user path. See [server](../src/server.md).
- Socket activation support in the server preserves the inherited listening socket and keeps the server running.
- No shared system unit is shipped.
