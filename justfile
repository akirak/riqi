set positional-arguments

build-dictionary ipadic_dir:
    rm -rf .riqi/dictionary
    cargo run --quiet -- build-dictionary --source "{{ipadic_dir}}" --output ".riqi/dictionary"

experiment +input:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ ! -d .riqi/dictionary ]; then
        echo "missing .riqi/dictionary; run: just build-dictionary <IPADIC_DIR>" >&2
        exit 1
    fi
    cargo run --quiet -- convert --temporary --dictionary .riqi/dictionary "$@"

repl:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ ! -d .riqi/dictionary ]; then
        echo "missing .riqi/dictionary; run: just build-dictionary <IPADIC_DIR>" >&2
        exit 1
    fi
    cargo run --quiet -- repl --temporary --dictionary .riqi/dictionary

serve:
    cargo run --quiet -- serve --socket .riqi/riqi.sock --db .riqi/riqi.db --dictionary .riqi/dictionary

test:
    cargo test

fmt:
    cargo fmt

clean:
    cargo clean
    rm -rf .riqi
