# Home Manager module

The Nix flake exports `homeManagerModules.default`, which runs one Riqi server per user under `systemd --user`.

## Example configuration

Add the flake as an input and import the module:

```nix
{
  inputs.riqi.url = "github:akirak/riqi";

  outputs =
    { nixpkgs, home-manager, riqi, ... }:
    {
      homeConfigurations.akira = home-manager.lib.homeManagerConfiguration {
        pkgs = nixpkgs.legacyPackages.x86_64-linux;
        modules = [
          riqi.homeManagerModules.default
          {
            services.riqi.enable = true;
          }
        ];
      };
    };
}
```

If your configuration imports the flake under a different attribute name, use that name instead of `riqi`.

## Options

| Option | Default | Description |
| --- | --- | --- |
| `services.riqi.enable` | `false` | Enable the per-user Riqi service. |
| `services.riqi.package` | `riqi.packages.${system}.default` | Package providing the `riqi` executable. |
| `services.riqi.socket` | `%t/riqi/riqi.sock` | UNIX socket path. `%t` is the systemd user runtime directory specifier (`$XDG_RUNTIME_DIR`). Set an absolute path to expose a literal path to clients. |
| `services.riqi.db` | `${config.xdg.stateHome}/riqi/riqi.db` | SQLite database storing contexts (`$XDG_STATE_HOME/riqi/riqi.db` by default). |
| `services.riqi.dictionary` | `riqi.packages.${system}.dictionary` | Directory containing the built kana-keyed dictionary. The derivation includes IPADIC's `COPYING` file. |
| `services.riqi.workers` | `null` | Number of conversion worker threads. When `null`, the server chooses `min(available_parallelism, 8)`. |

## What the module generates

When enabled, the module defines the systemd user service `riqi`:

- It starts `riqi serve` with the configured socket, database, dictionary, and optional workers.
- It sets `Restart=on-failure`, `RuntimeDirectory=riqi`, and `StateDirectory=riqi`, and installs the unit into `default.target`.
- The database defaults to the user's XDG state directory and the socket defaults to the user's XDG runtime directory, so the default configuration does not require root access.

This module runs a per-user server and therefore isolates contexts and sessions per user. For a shared multi-user deployment, see the system service notes in [Server](server.md).

## Protocol version

The module starts `riqi serve`, which speaks protocol version 1. The Emacs frontend defaults to `/run/riqi/riqi.sock`; to connect to the module's per-user socket, set `riqi-socket-file` or `RIQI_SOCKET` as described in [Emacs frontend](emacs.md).
