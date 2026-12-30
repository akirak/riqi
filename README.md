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

Generate a completion script for your shell (`bash`, `elvish`, `fish`, `powershell`, or `zsh`):

```sh
cargo run -- completions bash > riqi.bash
```

## Emacs frontend

`frontend/emacs` contains `riqi.el`, an Emacs input method frontend based on
[riben.el](https://github.com/akirak/emacs-dumb-japanese). It connects to a
running `riqi serve` instance over a UNIX socket and does not include the
English translation, personal noun database, `avy-riben`, or Org integration.

Add `frontend/emacs` to `load-path`, require `riqi`, and enable `riqi-mode` or
select the `japanese-riqi` input method (`japanese-riqi-katakana` for katakana).
Set `riqi-socket-file` if the server is not at `RIQI_SOCKET` or
`/run/riqi/riqi.sock`. Useful commands include `riqi-dispatch`,
`riqi-inc-counter`, `riqi-set-document-description`, and
`riqi-insert-from-minibuffer`; bind them in `riqi-mode-map` as in riben (for
example `C-j` to `riqi-dispatch`, `C-S-j` to `riqi-inc-counter`, and `q` to
`riqi-mode-disable`). Candidate access keys default to `asdfghjkl`, matching
the default candidate limit of 9. Run the Emacs ERT tests with
`just test-emacs`.

## Home-manager module

The flake exports `homeManagerModules.default`. When the flake is available as `riqi`, a home-manager
configuration can run the server as a systemd user service:

```nix
{
  imports = [ riqi.homeManagerModules.default ];
  services.riqi.enable = true;
}
```

By default the socket is `$XDG_RUNTIME_DIR/riqi/riqi.sock`, the SQLite database is
`$XDG_STATE_HOME/riqi/riqi.db`, and the dictionary is built in the Nix store from pinned IPADIC
(including the IPADIC `COPYING` file). All of these, plus `package` and `workers`, are overridable
under `services.riqi`.

## License

Everything in this repository is licensed under the MIT License (see
`LICENSES/MIT.txt`), except for the Emacs Lisp frontend in
`frontend/emacs`, which is licensed under the GNU General Public License
v3.0 or later (see `LICENSES/GPL-3.0-or-later.txt`).

## Dictionary license

`just download-dictionary` downloads the MeCab IPADIC archive `mecab-ipadic-2.7.0-20250920.tar.gz`
from `https://Lindera.dev/` and extracts it to `.riqi/ipadic/`. The generated `.riqi/dictionary` is
derived from that dictionary. Its license and copyright terms are included in `.riqi/ipadic/COPYING`
(NAIST and ICOT terms); consult that file before redistributing the downloaded dictionary data.
