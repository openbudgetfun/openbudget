{
  pkgs,
  lib,
  config,
  inputs,
  ...
}:

let
  isCI = builtins.getEnv "CI" != "";
  extra = inputs.ifiokjr-nixpkgs.packages.${pkgs.stdenv.hostPlatform.system};
  secretsPushHook = pkgs.writeShellScript "secrets-push-hook" ''
    set -euo pipefail
    root="$(${pkgs.gitMinimal}/bin/git rev-parse --show-toplevel)"
    export GITLEAKS_BIN=${pkgs.gitleaks}/bin/gitleaks
    exec ${pkgs.bash}/bin/bash "$root/scripts/check-push-secrets.sh" "$@"
  '';
in
{
  packages =
    with pkgs;
    [
      dprint
      extra.monochange
      extra.mdt
      gitleaks
      nixfmt
      rustup
      ktlint
      shfmt
    ]
    ++ lib.optionals stdenv.isDarwin [
      coreutils
      swiftformat
    ];

  dotenv.disableHint = true;

  env.OPENBUDGET_TEST_POSTGRES_BIN = "${pkgs.postgresql_16}/bin";

  git-hooks = {
    package = pkgs.prek;

    hooks = {
      "format:check" = {
        enable = true;
        name = "format:check";
        description = "Fail if any staged file is not properly formatted (dprint).";
        entry = "${pkgs.bash}/bin/bash scripts/check-staged-format.sh ${pkgs.dprint}/bin/dprint";
        pass_filenames = false;
        stages = [ "pre-commit" ];
      };

      "secrets:commit" = {
        enable = true;
        name = "secrets:commit";
        description = "Scan staged changes for leaked secrets with gitleaks.";
        entry = "${pkgs.gitleaks}/bin/gitleaks protect --staged --verbose --redact --config .gitleaks.toml";
        pass_filenames = false;
        stages = [ "pre-commit" ];
      };

    };
  };

  tasks."devenv:secrets-push-hook" = {
    exec = ''
      set -euo pipefail
      if ! hooks_dir="$(${pkgs.gitMinimal}/bin/git rev-parse --path-format=absolute --git-path hooks 2>/dev/null)"; then
        exit 0
      fi
      mkdir -p "$hooks_dir"
      rm -f "$hooks_dir/pre-push"
      ${pkgs.coreutils}/bin/install -m 0755 ${secretsPushHook} "$hooks_dir/pre-push"
    '';
    after = [ "devenv:git-hooks:install" ];
    before = [ "devenv:enterShell" ];
  };

  services = {
    postgres = {
      enable = !isCI;
      package = pkgs.postgresql_16;
      listen_addresses = "127.0.0.1";
      port = 8090;
      initialDatabases = [
        { name = "openbudget"; }
        { name = "openbudget_test"; }
      ];
      initialScript = ''
        CREATE USER postgres SUPERUSER PASSWORD 'changeme';
      '';
    };
  };

  scripts = {
    "server:start" = {
      exec = ''
        cd "$DEVENV_ROOT"
        DATABASE_URL="''${DATABASE_URL:-postgres://postgres:changeme@127.0.0.1:8090/openbudget}" \
          cargo run --locked --bin openbudget_kit
      '';
      description = "Start the unified OpenBudget LeptosKit server.";
    };

    "test:kit" = {
      exec = ''
        cd "$DEVENV_ROOT"
        set -e
        cargo test --locked -p openbudget-money -p openbudget_messages -p openbudget-api \
          -p openbudget-core -p openbudget-db -p openbudget_kit_shared -p openbudget_kit_app \
          -p openbudget-site -p openbudget-agent-views
        cargo test --locked -p openbudget_kit -p openbudget_kit_backend -p openbudget-reader-client \
          -p openbudget-reader-types -p openbudget-intake
      '';
      description = "Run the full OpenBudget LeptosKit test suite (zero Docker required).";
    };

    "bench:run" = {
      exec = ''
        cd "$DEVENV_ROOT"
        cargo run --locked --release -p openbudget-bench -- \
          --before benchmarks/before-serverpod.json \
          --compare benchmarks/baseline.json
      '';
      description = "Run performance, wire-size, and bundle-size benchmarks with emoji regression gate.";
    };

    "integrations:sync" = {
      exec = ''
        python3 "$DEVENV_ROOT/scripts/generate-integrations.py"
      '';
      description = "Regenerate integrations/openbudget plugin docs from MCP catalog.json.";
    };
  };
}
