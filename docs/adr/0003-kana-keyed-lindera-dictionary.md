---
status: accepted
date: 2026-12-30
---

# Lindera tokenizes kana through a reading-keyed dictionary

Conversion uses a Lindera-compatible dictionary compiled from IPADIC entries with the surface column replaced by normalized hiragana readings, retaining original kanji surfaces, POS, and costs, so Lindera's tokenizer can segment kana input into dictionary words. Stock IPADIC surface tokenization was rejected because Lindera matches written surfaces (e.g., 柿 vs カキ) and yields particles/unknowns on all-hiragana input; the reading-keyed layer maps tokens to kanji candidates.
