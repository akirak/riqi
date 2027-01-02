---
status: accepted
date: 2026-12-30
---

# Contexts are mutable heads over shared immutable change chains

A context's conversion settings are stored as a cons list of immutable change nodes (a patch of typed set/clear operations with a parent-change link); a context keeps a stable ID whose head points at its latest change, and forking a context copies the selected parent's current head so ancestor changes are shared rather than copied. Chosen over full-settings snapshots or creating a new context ID for every change because sessions stay bound to one context ID, forks remain cheap, and earlier forks keep their old state while changes to the parent do not propagate to them.
