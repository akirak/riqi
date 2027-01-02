{ self }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.services.riqi;

  system = pkgs.stdenv.hostPlatform.system;
in
{
  options.services.riqi = {
    enable = lib.mkEnableOption "the riqi kana-kanji conversion server";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${system}.default;
      defaultText = lib.literalExpression "riqi.packages.\${system}.default";
      description = "The riqi package providing the `riqi` executable.";
    };

    socket = lib.mkOption {
      type = lib.types.str;
      default = "%t/riqi/riqi.sock";
      description = ''
        UNIX socket path for the server. `%t` is the systemd user runtime directory specifier
        (`$XDG_RUNTIME_DIR`); set an absolute path to expose a literal path to clients.
      '';
    };

    db = lib.mkOption {
      type = lib.types.str;
      default = "${config.xdg.stateHome}/riqi/riqi.db";
      description = "Path to the SQLite database storing contexts.";
    };

    dictionary = lib.mkOption {
      type = lib.types.path;
      default = self.packages.${system}.dictionary;
      defaultText = lib.literalExpression "riqi.packages.\${system}.dictionary";
      description = "Directory containing the built riqi dictionary.";
    };

    workers = lib.mkOption {
      type = lib.types.nullOr lib.types.ints.positive;
      default = null;
      description = ''
        Number of conversion worker threads; when unset the server uses
        `min(available_parallelism, 8)`.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    systemd.user.sockets.riqi = {
      Unit.Description = "riqi kana-kanji conversion server socket";

      Socket = {
        ListenStream = cfg.socket;
        SocketMode = "0660";
      };

      Install.WantedBy = [ "sockets.target" ];
    };

    systemd.user.services.riqi = {
      Unit = {
        Description = "riqi kana-kanji conversion server";
        Requires = [ "riqi.socket" ];
        After = [ "riqi.socket" ];
      };

      Service = {
        ExecStart = lib.escapeShellArgs (
          [
            "${cfg.package}/bin/riqi"
            "serve"
            "--socket"
            cfg.socket
            "--db"
            cfg.db
            "--dictionary"
            (toString cfg.dictionary)
          ]
          ++ lib.optionals (cfg.workers != null) [
            "--workers"
            (toString cfg.workers)
          ]
        );
        Restart = "on-failure";
        StateDirectory = "riqi";
      };
    };
  };
}
