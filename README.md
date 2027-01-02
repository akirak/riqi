# Japanese Input Method for Emacs that Works Offline

Riqi (Rì Qǐ; 日企) is a Japanese input method for Emacs and a kana-kanji conversion server.

## Documentation

See the user documentatiokn.

## Development

See <./CONTRIBUTING.md>.

## Documentation

User documentation lives in `docs/src` and is published at <https://akirak.github.io/riqi/>.
Build it locally with `just docs` (output in `target/docs`) or preview it with `just docs-serve`.

## Licenses

Riqi uses different licenses for different parts of the repository:

- The Rust server, CLI, Nix configuration, tests, and documentation are generally licensed under the MIT License. See `LICENSES/MIT.txt`.
- The Emacs Lisp frontend in `frontend/emacs` is licensed under the GNU General Public License v3.0 or later. See `LICENSES/GPL-3.0-or-later.txt`.

### Dictionary data

The IPADIC archive downloaded by `just download-dictionary` or by the Nix dictionary derivation is obtained from <https://Lindera.dev/> and is not covered by Riqi's MIT license. Its license and copyright terms come from the original dictionary. Before redistributing the downloaded dictionary data, consult the `COPYING` file supplied with the IPADIC source (`.riqi/ipadic/COPYING` in the development environment, or `$DICTIONARY/COPYING` in the Nix dictionary output).
