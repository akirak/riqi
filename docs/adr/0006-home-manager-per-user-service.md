---
status: accepted
date: 2026-12-30
---

# Home-manager module runs a per-user riqi service

The flake exports a home-manager module that runs one `riqi` server per user under `systemd --user`, with its socket in `$XDG_RUNTIME_DIR` and its SQLite database in `$XDG_STATE_HOME`, deviating from ADR 0002's dedicated service user for the shared deployment. Home-manager operates as a normal user and cannot own a dedicated system user or group-gated socket; the dedicated-user system service remains the multi-user path, while per-user servers isolate contexts and sessions per user.
