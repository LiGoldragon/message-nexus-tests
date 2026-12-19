{
  description = "Message Nexus tests — the tests of Message Nexus 0.2.0, apart from its code";

  inputs = {
    base.url = "github:LiGoldragon/build-base";
  };

  # Every crate, third-party or member, is one buildRustCrate derivation.
  # Cargo.nix is generated from Cargo.lock by the build base's crate2nix and
  # committed, so evaluation imports no derivation. After editing a
  # Cargo.toml or Cargo.lock:
  #   nix run github:LiGoldragon/build-base#crate2nix -- generate
  outputs =
    { self, base }:
    let
      lib = base.inputs.nixpkgs.lib;
      cargoNix = ./Cargo.nix;
      # The Message package the process scenarios run, built from this
      # workspace's own Cargo.nix, where the message-nexus crates are git
      # dependencies at the one rev Cargo.toml pins. A git crate is a library
      # whose binaries Cargo.nix does not list, so each is named here, as the
      # message-nexus Cargo.toml names it; the build is that repository's, its
      # daemon on no feature and its translator crate on `default` and `text`.
      packages = lib.genAttrs base.lib.systems (
        system:
        let
          context = base.lib.contexts.${system};
          pkgs = context.pkgs;
          composed = base.lib.workspace.${system} { inherit cargoNix; };
          # A git crate built with its binaries, on a feature set.
          crateWith =
            crateName: binaries: features:
            let
              packageId = crateName;
              crates = composed.workspace.internal.builtRustCratesWithFeatures {
                inherit packageId features;
                buildRustCrateForPkgsFunc = composed.buildRustCrateForPkgsFor {
                  inherit packageId features;
                  runTests = false;
                };
                runTests = false;
              };
            in
            crates.crates.${packageId}.override (old: {
              crateOverrides = old.crateOverrides // {
                ${crateName} = attributes: (old.crateOverrides.${crateName} attributes) // { crateBin = binaries; };
              };
            });
          binary = name: path: requiredFeatures: { inherit name path requiredFeatures; };
          daemon = crateWith "message-nexus-daemon" [ (binary "message-nexus" "src/main.rs" [ ]) ] [ ];
          built =
            crateWith "message-nexus-translator"
              (map (name: binary name "src/bin/${name}.rs" [ "text" ]) [
                "message"
                "message-configuration"
                "message-meta"
                "message-pair"
                "message-place"
                "message-translator"
              ])
              [ "default" "text" ];
          translator = pkgs.runCommand "message-translator" { } ''
            mkdir -p "$out/bin"
            cp ${built}/bin/message-translator "$out/bin/message-translator"
          '';
          cli = pkgs.runCommand "message-nexus-cli" { } ''
            mkdir -p "$out/bin" "$out/libexec"
            for executable in message message-meta message-place message-configuration; do
              cp ${built}/bin/$executable "$out/bin/$executable"
            done
            cp ${built}/bin/message-pair "$out/libexec/message-pair-launcher"
          '';
          pair = pkgs.writeShellScriptBin "message-pair" ''
            if [[ $# -ne 1 ]]; then
              echo "usage: message-pair '<Place>'" >&2
              exit 64
            fi
            exec ${cli}/libexec/message-pair-launcher "$1" \
              ${daemon}/bin/message-nexus \
              ${translator}/bin/message-translator \
              70000 8388608 25 1048576 64
          '';
        in
        pkgs.symlinkJoin {
          name = "message-nexus";
          paths = [ daemon translator cli pair ];
        }
      );
      packageOf = pkgs: packages.${pkgs.stdenv.hostPlatform.system};
      workspace = base.lib.workspaceOutputs {
        inherit cargoNix;
        # The tests are written for every feature on, as `cargo test
        # --all-features` runs them, with the package's directory named.
        memberChecks =
          { pkgs, workspace, check, ... }:
          lib.mapAttrs (
            name: member:
            let
              packageId = member.packageId;
              features = lib.attrNames (workspace.internal.crates.${packageId}.features or { });
              # The base's own test build, so its dependencies are the base's derivations.
              tests = (check name features).tests;
            in
            pkgs.runCommand "check-${name}" { passthru = { inherit tests; }; } ''
              cp -r ${tests.src} "$NIX_BUILD_TOP/source"
              chmod -R u+w "$NIX_BUILD_TOP/source"
              cd "$NIX_BUILD_TOP/source"
              mkdir -p "$(cat ${tests}/target-tmpdir)"
              export MESSAGE_NEXUS_PACKAGE=${packageOf pkgs}
              for binary in ${tests}/tests/*; do
                echo "running $(basename "$binary")"
                "$binary"
              done
              touch $out
            ''
          ) workspace.workspaceMembers;
        extraChecks =
          { pkgs, workspace, toolchain, doc, ... }:
          let
            docChecks = lib.listToAttrs (
              map (member: {
                name = "doc-${member}";
                value = doc member (lib.attrNames (workspace.internal.crates.${workspace.workspaceMembers.${member}.packageId}.features or { })) [ "-D" "warnings" ];
              }) (lib.attrNames workspace.workspaceMembers)
            );
          in
          docChecks
          // {
            fmt = pkgs.runCommand "message-nexus-tests-fmt" { nativeBuildInputs = [ toolchain ]; } ''
              export HOME="$TMPDIR"
              cd ${./.}
              cargo fmt --all --check
              touch "$out"
            '';
          };
      };
    in
    {
      # The Message package the process scenarios run, named here so a run by
      # hand takes its directory from `nix build .#message`.
      packages = lib.mapAttrs (
        system: built: built // { message = packages.${system}; }
      ) workspace.packages;
      inherit (workspace) checks devShells;
    };
}
