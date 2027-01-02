---
status: accepted
date: 2026-12-30
---

# Dedicated service user owns one shared SQLite database and socket

The systemd service runs as a dedicated user that owns the WAL-mode SQLite database and the UNIX socket; local clients are admitted through socket group permissions (mode 0660), all writes serialize through the server process, and contexts persist across restarts while sessions do not. Per-user daemons or separate databases were rejected because the server may run under a different user than its clients; SO_PEERCRED-based multi-user isolation is deferred until it is required.
