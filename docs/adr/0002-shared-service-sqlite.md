# Dedicated service user owns one shared SQLite database and socket

## Status

Accepted — 2026-12-30

## Context

The default paths target a system deployment: `/run/riqi/riqi.sock`, `/var/lib/riqi/riqi.db`, and `/var/lib/riqi/dictionary`. The server may run under a dedicated service user while clients run as ordinary users, so access must be granted without sharing a user identity.

Per-user daemons and separate per-user databases were rejected because clients may belong to different users than the server. `SO_PEERCRED`-based multi-user isolation is deferred until it is required. The later home-manager deployment adds a per-user service path for environments that cannot run a system service; see [ADR 0006](0006-home-manager-per-user-service.md).

## Decision

The systemd service runs as a dedicated user that owns the WAL-mode SQLite database and the UNIX socket. Local clients are admitted through socket group permissions (mode `0660`), and all writes serialize through the server process.

Contexts persist across restarts while sessions do not. The server opens SQLite in WAL mode with foreign keys enabled and a busy timeout, stores contexts and changes in that database, and keeps a single connection handle guarded by a mutex. Direct socket binding creates the socket directory, removes a stale socket, rejects an existing non-socket path, then binds and sets mode `0660`. Socket activation accepts the inherited listening descriptor.

## Consequences

- Contexts and changes survive restarts; sessions remain ephemeral.
- Cursors survive restarts because their signing secret is stored in the database's `meta` table. See [conversion](../src/conversion.md) and [server](../src/server.md).
- Dedicated-user ownership and socket mode `0660` are deployment responsibilities; the code sets the socket mode but does not enforce the serving user's identity or inspect peer credentials. See [src/server.rs](../../src/server.rs) and [src/context.rs](../../src/context.rs).
- All writes go through one server process and one mutex-guarded SQLite connection, serializing storage access.
- The dedicated-user design covers the shared system service; the home-manager module runs per-user servers instead, as recorded in [ADR 0006](0006-home-manager-per-user-service.md).
