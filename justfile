set positional-arguments

download-dictionary:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -e .riqi/dictionary ]; then
        echo ".riqi/dictionary already exists; skipping download"
        exit 0
    fi
    mkdir -p .riqi
    stage="$(mktemp -d .riqi/download.XXXXXX)"
    trap 'rm -rf "$stage"' EXIT
    archive="$stage/ipadic.tar.gz.part"
    echo "downloading IPADIC source..."
    curl -fsSL "https://Lindera.dev/mecab-ipadic-2.7.0-20250920.tar.gz" -o "$archive"
    echo "a7ba9f645ffe7094e56ae1c4a81d100df8fbb1e28bbe1792622e9728e162db3d  $archive" | sha256sum -c -
    mkdir -p "$stage/ipadic"
    tar -xzf "$archive" --strip-components=1 -C "$stage/ipadic"
    cargo run --quiet -- build-dictionary --source "$stage/ipadic" --output "$stage/dictionary"
    rm -rf .riqi/ipadic
    mv "$stage/ipadic" .riqi/ipadic
    mv "$stage/dictionary" .riqi/dictionary
    echo "installed .riqi/dictionary (IPADIC license: .riqi/ipadic/COPYING)"

build-dictionary ipadic_dir:
    rm -rf .riqi/dictionary
    cargo run --quiet -- build-dictionary --source "{{ipadic_dir}}" --output ".riqi/dictionary"

experiment +input:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ ! -d .riqi/dictionary ]; then
        echo "missing .riqi/dictionary; run: just download-dictionary" >&2
        exit 1
    fi
    cargo run --quiet -- convert --temporary --dictionary .riqi/dictionary "$@"

repl:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ ! -d .riqi/dictionary ]; then
        echo "missing .riqi/dictionary; run: just download-dictionary" >&2
        exit 1
    fi
    cargo run --quiet -- repl --temporary --dictionary .riqi/dictionary

serve:
    cargo run --quiet -- serve --socket .riqi/riqi.sock --db .riqi/riqi.db --dictionary .riqi/dictionary

test:
    cargo test

test-emacs:
    emacs -Q --batch -L frontend/emacs -L frontend/emacs/test -l ert -l frontend/emacs/test/riqi-decode-test.el -l frontend/emacs/test/riqi-posframe-test.el -l frontend/emacs/test/riqi-client-test.el -l frontend/emacs/test/riqi-mode-test.el -f ert-run-tests-batch-and-exit

docs:
    mdbook build docs --dest-dir target/docs

docs-serve:
    mdbook serve docs --dest-dir target/docs

fmt:
    cargo fmt

clean:
    cargo clean
    rm -rf .riqi
