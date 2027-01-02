---
status: accepted
date: 2026-12-30
---

# Candidate pagination uses a self-contained cursor capped at 1000

Conversion responses return an opaque `next_cursor` bound to the conversion request inputs (`context_id`, body, effective languages, surrounding text), and follow-up pages send it as `cursor`; servers keep no pagination state, cursors survive restarts, and malformed or mismatched cursors return `invalid_cursor`. Chosen over numeric offsets because the cursor validates request continuity and prevents forged deep offsets; the total reachable range is capped at 1000 globally ordered best-first candidates, with the final page truncated and `next_cursor: null`, to bound deep N-best recomputation cost.
