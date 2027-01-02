# Contexts are mutable heads over shared immutable change chains

## Status

Accepted — 2026-12-30

## Context

A context carries conversion settings, and sessions stay bound to one context ID for their lifetime. Forking should be cheap, and earlier forks should keep their old state when the parent changes.

Full-settings snapshots and creating a new context ID for every change were rejected: sessions stay bound to one context ID, so a context's identity must be stable across changes. Sharing ancestor state avoids copying settings on fork.

## Decision

A context's conversion settings are stored as a cons list of immutable change nodes: each change is a patch of typed set and clear operations with a parent-change link. A context keeps a stable ID whose head points at its latest change.

Forking a context copies the selected parent's current head, so ancestor changes are shared rather than copied. A new context ID is generated only for a new context; an empty initial patch reuses the parent's head directly.

Settings are materialized by walking the ancestor chain and applying patches to reconstruct the effective conversion settings.

## Consequences

- Contexts forked from the same ancestor share change nodes, so forks are cheap.
- Earlier forks keep their old state while changes to the parent do not propagate to them; new forks inherit the parent's latest head. See [conversion](../src/conversion.md) and [GLOSSARY](../../GLOSSARY.md).
- Settings persist across restarts in SQLite's `changes` and `contexts` tables. See [src/context.rs](../../src/context.rs).
- The storage is append-only: there is no context deletion, pruning, or chain compaction, so contexts and change chains accumulate. Chains are bounded by a guard that rejects overlong ancestor walks.
