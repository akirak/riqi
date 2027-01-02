---
status: accepted
date: 2026-12-30
---

# Emacs frontend keeps one long-lived session per buffer

The Emacs frontend keeps one lazily opened session per buffer, bound to one context per buffer, and reconnects by forking from the buffer's last context ID when that session drops; killing the buffer closes the session while the context remains persisted by the server. Per-buffer sessions were chosen over one global Emacs session/context (which cannot scope per-document conversion settings) and over a fresh session/context per conversion (which proliferates contexts and loses head continuity); no file-to-context registry is maintained, so two buffers visiting the same file get separate contexts.
