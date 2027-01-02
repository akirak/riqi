# Dictionary

Riqi converts against a kana-keyed dictionary built from IPADIC. It is not the raw IPADIC dictionary: `riqi build-dictionary` rewrites each lexicon entry so that its lookup surface is the normalized hiragana reading while retaining the original kanji surface and costs. This lets Lindera tokenize all-hiragana input such as `かき` and maps the resulting tokens to kanji candidates such as `柿`.

## Building a dictionary

```sh
riqi build-dictionary --source <IPADIC_DIR> --output <DICT_DIR>
```

The source directory must contain:

- `matrix.def`
- `char.def`
- `unk.def`
- at least one `.csv` lexicon file

Every CSV row must have at least 13 fields. Riqi uses field 12 (the IPADIC reading) as the lookup key, falling back to the original surface when the reading is empty, and appends the original surface to the output row. Empty rows are skipped.

The output directory is created when missing and must otherwise be empty. A successful command reports the number of lexicon files and entries written:

```text
built kana-keyed dictionary from <files> lexicon file(s) (<entries> entries) into <DICT_DIR>
```

The output contains the Lindera dictionary binary files (`dict.*`, `matrix.mtx`, `unk.bin`, `char_def.bin`) plus `metadata.json`.

## Development recipe

In a development checkout, `just download-dictionary` downloads `mecab-ipadic-2.7.0-20250920.tar.gz` from Lindera, verifies its SHA-256 checksum, and builds `.riqi/dictionary` while keeping the unpacked source in `.riqi/ipadic`:

```sh
just download-dictionary
```

To rebuild from an already-unpacked IPADIC directory:

```sh
just build-dictionary /path/to/mecab-ipadic-2.7.0-20250920
```

## Nix derivation

The flake exposes `packages.dictionary`:

```sh
nix build .#dictionary
```

It fetches the same pinned IPADIC archive, runs `riqi build-dictionary`, and copies IPADIC's `COPYING` file into the output store path. The Home Manager module uses this derivation by default.

## IPADIC license

The IPADIC archive is downloaded from <https://Lindera.dev/>. Its license and copyright terms come from the original dictionary, not from Riqi. When redistributing the dictionary or a build that includes it, consult the `COPYING` file from the unpacked source:

- Development checkout: `.riqi/ipadic/COPYING`
- Nix dictionary output: `$DICTIONARY/COPYING`

Riqi's own source is licensed as described in [License](license.md). The dictionary data keeps the terms of the upstream IPADIC distribution.
