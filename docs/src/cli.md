# Command-line interface

```text
riqi <COMMAND>

Commands:
  serve             Run the conversion server
  build-dictionary  Build a kana-keyed dictionary from an unpacked IPADIC source directory
  convert           Convert one body of text and print the JSON response
  repl              Convert each non-empty input line and print plain candidate text
  completions       Generate shell completion scripts
```

## Connection selection

`riqi convert` and `riqi repl` either connect to an existing server or start a temporary in-process server:

- `--socket <SOCKET>` connects to an existing server. Without the flag, the client uses `RIQI_SOCKET` when set and non-empty, otherwise `/run/riqi/riqi.sock`.
- `--temporary` starts an ephemeral server with one worker, a temporary socket and database, and shuts it down when the command exits. It needs a dictionary directory from `--dictionary`, else `RIQI_DICTIONARY`, else `/var/lib/riqi/dictionary`.
- `--dictionary` with `--temporary` selects the dictionary used by the ephemeral server.

## Query options

The following options are shared by `convert` and `repl`:

| Option | Meaning |
| --- | --- |
| `--source-language <TAG>` | Source language tag for the body. Only `ja-Hira` is currently supported; default `ja-Hira`. |
| `--target-language <TAG>` | Target language tag for candidates. Only `ja` is currently supported; default `ja`. |
| `--before <TEXT>` | Optional surrounding text before the body. |
| `--after <TEXT>` | Optional surrounding text after the body. |
| `--limit <N>` | Maximum number of candidates per response page; server default 10, range 1–100. Values above 100 are clamped to 100. |

Surrounding text is ephemeral. It is never persisted and does not appear in stored contexts; it is bound into pagination cursors so pages cannot be reused with different surrounding text.

## `riqi convert`

```text
riqi convert [OPTIONS] <INPUT>...
```

Multiple positional arguments are joined with single spaces into the body. By default the command prints one line of compact JSON. `--pretty` pretty-prints the response.

This abridged example shows the response shape:

```json
{
  "candidates": [
    { "text": "カキ", "score": 3681 },
    { "text": "火器", "score": 4778 }
  ],
  "next_cursor": "<opaque token>"
}
```

Each candidate has a `text` string, a numeric `score` (raw path cost, lower is better), an optional `description` string, and an optional `segments` array present only for multi-segment candidates. Each segment has a required `text` string, a required `source` string (its slice of the request body), and an optional `description` string, without a `score`. `next_cursor` is an opaque string when more candidates are available, or `null` on the last page.

For example, this command prints only the candidate texts:

```sh
riqi convert --temporary --dictionary .riqi/dictionary --limit 3 かき | jq '.candidates | map(.text)'
```

```text
[
  "カキ",
  "火器",
  "柿"
]
```

Exit status:

- `0` — the response is a conversion response.
- `1` — the server returned an API error; the JSON error object is still printed to standard output.
- `2` — a local or connection error (missing dictionary, unreachable socket, or invalid command-line usage); details are written to standard error.

## `riqi repl`

```text
riqi repl [OPTIONS]
```

The REPL reads standard input line by line. Blanks and lines containing only whitespace are skipped. For each non-empty line it requests candidates and prints each candidate's `text` on its own line, followed by the next prompt. Prompts are always written, including when standard input is piped:

```sh
printf 'にほんご\nかき\n' | riqi repl --temporary --dictionary .riqi/dictionary --limit 3
```

```text
ja-Hira|ja > 日本語
二ホン後
二本後
ja-Hira|ja > カキ
火器
柿
ja-Hira|ja >
```

The prompt shows the effective source and target language tags. API errors for one line are printed to standard error and the REPL continues; connection or local errors exit with status `2`.

## `riqi completions`

Generate a completion script for your shell:

```text
riqi completions <SHELL>
```

`<SHELL>` is one of `bash`, `elvish`, `fish`, `powershell`, or `zsh`. For example:

```sh
riqi completions bash > riqi.bash
```

From a Cargo checkout, use `cargo run -- completions bash > riqi.bash`.

## `riqi build-dictionary`

```text
riqi build-dictionary --source <IPADIC_DIR> --output <DICT_DIR>
```

See [Dictionary](dictionary.md) for input requirements and output details.
