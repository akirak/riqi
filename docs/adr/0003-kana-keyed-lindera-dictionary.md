# Lindera tokenizes kana through a reading-keyed dictionary

## Status

Accepted — 2026-12-30

## Context

Conversion must accept kana input, including all-hiragana text. Stock IPADIC surface tokenization was rejected because Lindera matches written surfaces (for example, 柿 versus カキ) and yields particles and unknowns on all-hiragana input.

The lookup key therefore needs to be the reading rather than the written surface, while candidates still need their original kanji surfaces.

## Decision

Conversion uses a Lindera-compatible dictionary compiled from IPADIC entries with the surface column replaced by normalized hiragana readings. Original kanji surfaces, part-of-speech information, and costs are retained; the original surface is appended as an extra dictionary field.

At runtime, katakana and half-width katakana are normalized to hiragana before tokenization, so Lindera can segment kana input into dictionary words. The reading-keyed layer maps tokens to kanji candidates using the retained original surfaces.

## Consequences

- Kana, katakana, and half-width katakana inputs share lookup keys and produce the same candidate pool; unknown or non-kana text is preserved. See [conversion](../src/conversion.md) and [integration tests](../../tests/integration.rs).
- Building a dictionary requires `matrix.def`, `char.def`, `unk.def`, and at least one CSV source file; the output directory must be missing or empty. See [dictionary](../src/dictionary.md) and [src/dictionary.rs](../../src/dictionary.rs).
- The generated dictionary includes Lindera binary files and metadata declaring the extra `original_surface` field. See [src/dictionary.rs](../../src/dictionary.rs) and [ipadic-metadata.json](../../assets/ipadic-metadata.json).
- Dictionary data comes from upstream IPADIC and is licensed separately from the MIT-licensed code. See [dictionary](../src/dictionary.md).
- Normalization is implemented in [src/kana.rs](../../src/kana.rs).
