# riqi

Riqi is a kana-kanji conversion server that speaks NDJSON over a UNIX socket.

## Quick start

Prepare a conversion dictionary:

```sh
just download-dictionary
```

Then experiment or run the server:

```sh
just experiment かき
printf 'にほんご\nかき\n' | just repl
just serve
```

To build from an already-unpacked IPADIC source directory instead:

```sh
just build-dictionary /path/to/mecab-ipadic-2.7.0-20250920
```

The binary is also available directly:

```sh
cargo run -- convert --temporary --dictionary .riqi/dictionary かき
cargo run -- convert --temporary --pretty --limit 3 --dictionary .riqi/dictionary かき
cargo run -- repl --temporary --dictionary .riqi/dictionary
```

## Dictionary license

`just download-dictionary` downloads the MeCab IPADIC archive `mecab-ipadic-2.7.0-20250920.tar.gz`
from `https://Lindera.dev/` and extracts it to `.riqi/ipadic/`. The generated `.riqi/dictionary` is
derived from that dictionary. Its license and copyright terms are included in `.riqi/ipadic/COPYING`
(NAIST and ICOT terms); consult that file before redistributing the downloaded dictionary data.
