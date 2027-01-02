{
  inputs = {
    flake-parts.url = "github:hercules-ci/flake-parts";

    treefmt-nix.url = "github:numtide/treefmt-nix";

    rust-overlay.url = "github:oxalica/rust-overlay";
    crane.url = "github:ipetkov/crane";
  };

  # Add settings for your binary cache.
  # nixConfig = {
  #   extra-substituters = [
  #   ];
  #   extra-trusted-public-keys = [
  #   ];
  # };

  outputs =
    inputs@{
      self,
      nixpkgs,
      flake-parts,
      ...
    }:
    let
      # For details on these options, See
      # https://github.com/oxalica/rust-overlay?tab=readme-ov-file#cheat-sheet-common-usage-of-rust-bin
      #
      # Channel of the Rust toolchain (stable or beta).
      rustChannel = "stable";
      # Version (latest or specific date/semantic version)
      rustVersion = "latest";
      # Profile (default or minimal)
      rustProfile = "default";
    in
    flake-parts.lib.mkFlake { inherit inputs; } {
      systems = nixpkgs.lib.systems.flakeExposed;

      imports = [
        inputs.treefmt-nix.flakeModule
      ];

      perSystem =
        {
          config,
          system,
          pkgs,
          lib,
          craneLib,
          commonArgs,
          ...
        }:
        let
          riqi = craneLib.buildPackage (
            commonArgs
            // {
              cargoArtifacts = craneLib.buildDepsOnly commonArgs;
            }
          );

          docsSource = lib.fileset.toSource {
            root = ./docs;
            fileset = lib.fileset.unions [
              ./docs/book.toml
              ./docs/src
            ];
          };

          docs =
            pkgs.runCommand "riqi-docs-0"
              {
                nativeBuildInputs = [ pkgs.mdbook ];
              }
              ''
                mdbook build ${docsSource} --dest-dir "$out"
              '';
        in
        {
          _module.args = {
            pkgs = import nixpkgs {
              inherit system;
              overlays = [ inputs.rust-overlay.overlays.default ];
            };
            craneLib = (inputs.crane.mkLib pkgs).overrideToolchain (
              pkgs: pkgs.rust-bin.${rustChannel}.${rustVersion}.${rustProfile}
            );
            commonArgs = {
              # You may have to set the package name and the version explicitly.
              pname = "riqi";
              version = "0";

              src = lib.fileset.toSource {
                root = ./.;
                fileset = lib.fileset.unions [
                  ./Cargo.toml
                  ./Cargo.lock
                  ./src
                  ./assets
                ];
              };

              # nativeBuildInputs = [
              #   pkgs.pkg-config
              # ];

              # buildInputs = [
              #   pkgs.openssl
              # ];
            };
          };

          packages = {
            default = riqi;
            inherit docs;

            dictionary =
              pkgs.runCommand "riqi-dictionary-0"
                {
                  nativeBuildInputs = [
                    riqi
                    pkgs.gnutar
                    pkgs.gzip
                  ];

                  ipadic = pkgs.fetchurl {
                    url = "https://Lindera.dev/mecab-ipadic-2.7.0-20250920.tar.gz";
                    hash = "sha256-p7qfZF/+cJTlauHEqB0QDfj7seKLvheSYi6XKOFi2z0=";
                  };
                }
                ''
                  mkdir -p source "$out"
                  tar -xzf "$ipadic" --strip-components=1 -C source
                  riqi build-dictionary --source source --output "$out"
                  install -m 0644 source/COPYING "$out/COPYING"
                '';
          };

          devShells.default = craneLib.devShell {
            inputsFrom = [
              # Disable this when you first generate Cargo.lock
              # config.packages.default
            ];

            packages = [
              pkgs.mdbook
              pkgs.rust-analyzer-unwrapped
              # If your repository is a polyglot project, add other dependencies
              # such as corepack, typescript, etc.
            ];

            RUST_SRC_PATH = "${
              pkgs.rust-bin.${rustChannel}.${rustVersion}.rust-src
            }/lib/rustlib/src/rust/library";
          };

          treefmt = {
            projectRootFile = "flake.nix";
            settings.excludes = [
              ".direnv/*"
              "target/*"
              # "node_modules/*"
            ];
            programs = {
              nixfmt.enable = true;
              rustfmt.enable = true;
              zizmor.enable = true;
            };
          };
        };
    }
    // {
      homeManagerModules.default = import ./nix/home-manager.nix { inherit self; };
    };
}
