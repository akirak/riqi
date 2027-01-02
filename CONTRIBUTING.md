# Development

## Development with Nix

The project provides a Nix development shell with the Rust toolchain, rust-analyzer, and mdBook:

```sh
nix develop
```

The `justfile` defines non-standard commands needed for development, which should be run in the shell.

## Documentation site

The user documentation is an [mdBook](https://rust-lang.github.io/mdBook/) book configured by `docs/book.toml`, with Markdown sources in `docs/src/`.

Build the site locally:

```sh
just docs
```

The output is written to `target/docs`. Preview it with live reload:

```sh
just docs-serve
```

Inside the Nix development shell, `mdbook` is available on `PATH`. Without the shell, you can build the site as a Nix derivation:

```sh
nix build .#docs
```

The flake also exposes `packages.docs` for this derivation.

## Publishing to GitHub Pages

The GitHub Actions workflow in `.github/workflows/pages.yml` builds `.#docs` on pushes to `master` and on manual dispatch, uploads the static output as a Pages artifact, and deploys it with the official GitHub Pages actions. The expected site URL is <https://akirak.github.io/riqi/>.

For the workflow to deploy, the repository must have GitHub Pages enabled with its source set to **GitHub Actions** (Settings → Pages → Build and deployment → Source). The workflow runs with `contents: read` for the build job and `pages: write` plus `id-token: write` for the deployment job.

## Architecture decisions

Design decisions for the server, storage, dictionary, and frontend live in `docs/adr/`. Domain terminology is defined in `GLOSSARY.md` at the repository root.
