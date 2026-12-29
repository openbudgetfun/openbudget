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
  monoPkgs = inputs.ifiokjr-nixpkgs-monochange.packages.${pkgs.stdenv.hostPlatform.system};
  secretsPushHook = pkgs.writeShellScript "secrets-push-hook" ''
    # Managed by OpenBudget devenv:secrets-push-hook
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
      monoPkgs.monochange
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
      git_bin=${pkgs.gitMinimal}/bin/git
      coreutils=${pkgs.coreutils}/bin

      if ! hooks_dir="$($git_bin rev-parse --path-format=absolute --git-path hooks 2>/dev/null)"; then
        exit 0
      fi
      if ! common_dir="$($git_bin rev-parse --path-format=absolute --git-common-dir 2>/dev/null)"; then
        echo "secrets-push-hook: conflict: cannot resolve the repository git directory." >&2
        exit 1
      fi

      conflict() {
        echo "secrets-push-hook: conflict: $1" >&2
        exit 1
      }

      hooks_dir="''${hooks_dir%/}"
      default_hooks_dir="''${common_dir%/}/hooks"
      configured_hooks_path=""
      if configured_hooks_path="$($git_bin config --get core.hooksPath 2>/dev/null)"; then
        :
      else
        configured_hooks_path=""
      fi
      if [ -n "$configured_hooks_path" ]; then
        configured_hooks_abs="$configured_hooks_path"
        case "$configured_hooks_path" in
        /*) ;;
        *) configured_hooks_abs="$PWD/$configured_hooks_path" ;;
        esac
        if [ -L "$configured_hooks_abs" ]; then
          conflict "core.hooksPath is a symlink; refusing to touch symlinked directories."
        fi
      fi
      if [ -L "$default_hooks_dir" ] || [ -L "$hooks_dir" ]; then
        conflict "hooks directory is a symlink; refusing to touch symlinked directories."
      fi
      if [ -n "$configured_hooks_path" ] && [ "$hooks_dir" != "$default_hooks_dir" ]; then
        conflict "core.hooksPath is configured outside the repository hooks directory; refusing to install or replace hooks there."
      fi
      if [ "$hooks_dir" != "$default_hooks_dir" ]; then
        conflict "resolved hooks directory differs from the repository hooks directory; refusing to touch external hooks."
      fi
      if [ -e "$hooks_dir" ] && [ ! -d "$hooks_dir" ]; then
        conflict "hooks path exists but is not a directory; refusing to replace it."
      fi

      hook_path="$hooks_dir/pre-push"
      if [ -L "$hook_path" ]; then
        conflict "existing pre-push is a symlink; refusing to replace it."
      fi
      if [ -e "$hook_path" ] && [ ! -f "$hook_path" ]; then
        conflict "existing pre-push is not a regular file; refusing to replace it."
      fi

      repo_root=""
      if ! repo_root="$($git_bin rev-parse --show-toplevel 2>/dev/null)"; then
        repo_root=""
      fi
      repo_root="''${repo_root%/}"

      is_managed_hook() {
        [ -f "$hook_path" ] && [ ! -L "$hook_path" ] || return 1
        local hook_hash managed_hash
        hook_hash="$($coreutils/sha256sum "$hook_path")"
        managed_hash="$($coreutils/sha256sum ${secretsPushHook})"
        [ "''${hook_hash%% *}" = "''${managed_hash%% *}" ]
      }

      is_legacy_managed_hook() {
        [ -f "$hook_path" ] && [ ! -L "$hook_path" ] || return 1
        local -a lines=()
        mapfile -t lines <"$hook_path"
        [ "''${#lines[@]}" -eq 6 ] || return 1
        case "''${lines[0]}" in
        '#!/nix/store/'*'/bin/bash') ;;
        *) return 1 ;;
        esac
        [ "''${lines[1]}" = 'set -euo pipefail' ] || return 1
        case "''${lines[2]}" in
        'root="$(/nix/store/'*'/bin/git rev-parse --show-toplevel)"') ;;
        *) return 1 ;;
        esac
        case "''${lines[3]}" in
        'export GITLEAKS_BIN=/nix/store/'*'/bin/gitleaks') ;;
        *) return 1 ;;
        esac
        case "''${lines[4]}" in
        'exec /nix/store/'*'/bin/bash "$root/scripts/check-push-secrets.sh" "$@"') ;;
        *) return 1 ;;
        esac
        [ -z "''${lines[5]}" ] || return 1
      }

      is_stock_prek_hook() {
        [ -f "$hook_path" ] && [ ! -L "$hook_path" ] || return 1
        local -a lines=()
        mapfile -t lines <"$hook_path"
        [ "''${#lines[@]}" -eq 14 ] || return 1
        [ "''${lines[0]}" = '#!/bin/sh' ] || return 1
        [ "''${lines[1]}" = '# File generated by prek: https://github.com/j178/prek' ] || return 1
        [ "''${lines[2]}" = '# ID: 182c10f181da4464a3eec51b83331688' ] || return 1
        [ -z "''${lines[3]}" ] || return 1
        [ "''${lines[4]}" = 'HERE="$(cd "$(dirname "$0")" && pwd)"' ] || return 1
        case "''${lines[5]}" in
        'PREK="/'*'/prek"') ;;
        *) return 1 ;;
        esac
        [ -z "''${lines[6]}" ] || return 1
        [ "''${lines[7]}" = '# Check if the full path to prek is executable, otherwise fallback to PATH' ] || return 1
        [ "''${lines[8]}" = 'if [ ! -x "$PREK" ]; then' ] || return 1
        [ "''${lines[9]}" = '    PREK="prek"' ] || return 1
        [ "''${lines[10]}" = 'fi' ] || return 1
        [ -z "''${lines[11]}" ] || return 1
        [ -z "''${lines[13]}" ] || return 1

        local exec_line="''${lines[12]}" rest config_arg="" config_seen=0
        local suffix=' -- "$@"'
        case "$exec_line" in
        'exec "$PREK" hook-impl --hook-dir "$HERE" --script-version 4 --hook-type=pre-push -- "$@"')
          ;;
        'exec "$PREK" hook-impl --hook-dir "$HERE" --script-version 4 --hook-type=pre-push --config='*' -- "$@"')
          rest="''${exec_line#*--hook-type=pre-push --config=}"
          config_arg="''${rest%"$suffix"}"
          config_seen=1
          ;;
        'exec "$PREK" hook-impl --hook-dir="$HERE" --script-version=4 --hook-type=pre-push -- "$@"')
          ;;
        'exec "$PREK" hook-impl --hook-dir="$HERE" --script-version=4 --hook-type=pre-push --config='*' -- "$@"')
          rest="''${exec_line#*--hook-type=pre-push --config=}"
          config_arg="''${rest%"$suffix"}"
          config_seen=1
          ;;
        *) return 1 ;;
        esac

        if [ "$config_seen" -eq 1 ]; then
          case "$config_arg" in
          \"*\")
            config_arg="''${config_arg#\"}"
            config_arg="''${config_arg%\"}"
            ;;
          *\"*) return 1 ;;
          esac
          [ -n "$config_arg" ] || return 1
          case "$config_arg" in
          '.pre-commit-config.yaml' | './.pre-commit-config.yaml') ;;
          *)
            [ -n "$repo_root" ] && [ "$config_arg" = "$repo_root/.pre-commit-config.yaml" ] || return 1
            ;;
          esac
        fi
        return 0
      }

      if [ -e "$hook_path" ]; then
        if is_managed_hook; then
          exit 0
        fi
        if ! is_legacy_managed_hook && ! is_stock_prek_hook; then
          conflict "existing unrelated pre-push hook at $hook_path; refusing to overwrite it."
        fi
      fi

      $coreutils/mkdir -p "$hooks_dir"
      tmp_hook="$($coreutils/mktemp "$hooks_dir/.pre-push.openbudget.XXXXXX")"
      cleanup_tmp_hook() {
        $coreutils/rm -f -- "$tmp_hook"
      }
      trap cleanup_tmp_hook EXIT
      $coreutils/install -m 0755 ${secretsPushHook} "$tmp_hook"
      $coreutils/mv -f -- "$tmp_hook" "$hook_path"
      trap - EXIT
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
          -p openbudget-site -p openbudget-agent-views -p openbudget-mail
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
