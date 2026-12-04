{
  description = "nix-regedit: a registry-editor style GUI for Nix flakes";

  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    crane.url = "github:ipetkov/crane";
  };

  outputs =
    {
      self,
      nixpkgs,
      flake-utils,
      crane,
      ...
    }:
    let
      binaryInfo =
        if builtins.pathExists ./binary-url.json then
          builtins.fromJSON (builtins.readFile ./binary-url.json)
        else
          null;

      desktopPostInstall =
        if builtins.pathExists ./nix-regedit.desktop then
          ''
            install -Dm644 ${./nix-regedit.desktop} "$out/share/applications/nix-regedit.desktop"
          ''
        else
          "";

      mkBinary =
        {
          system,
          tag ? (
            if binaryInfo == null then throw "nix-regedit: binary-url.json is missing" else binaryInfo.latest
          ),
          package ? "nix-regedit",
        }:
        let
          release =
            if binaryInfo == null then
              throw "nix-regedit: binary-url.json is missing"
            else
              binaryInfo.releases.${tag}
                or (throw "nix-regedit: release '${tag}' is not recorded in binary-url.json");
          packageInfo =
            release.packages.${package}
              or (throw "nix-regedit: package '${package}' is not recorded in release '${tag}'");
          pkgs = import nixpkgs { inherit system; };
        in
        pkgs.callPackage ./nix/binary.nix {
          name = package;
          program = packageInfo.program or package;
          inherit (packageInfo) file;
          info = {
            inherit (binaryInfo) repo system;
            inherit (release) tag version;
            inherit (packageInfo) url hash;
          };
          postInstall = desktopPostInstall;
        };
    in
    flake-utils.lib.eachSystem [ "x86_64-linux" "aarch64-linux" ] (
      system:
      let
        pkgs = import nixpkgs { inherit system; };
        inherit (pkgs) lib;

        craneLib = crane.mkLib pkgs;

        runtimePath = lib.makeBinPath (
          with pkgs;
          [
            nix
            nixd
            nixfmt
          ]
        );

        nativeBuildInputs = with pkgs; [
          pkg-config
          wrapGAppsHook4
        ];

        buildInputs = with pkgs; [
          gtk4
          libadwaita
          glib
        ];

        commonArgs = {
          pname = "nix-regedit";
          version = "0.1.0";
          src = lib.cleanSource ./.;
          inherit nativeBuildInputs buildInputs;
          doCheck = true;
        };

        cargoArtifacts = craneLib.buildDepsOnly commonArgs;

        nix-regedit = craneLib.buildPackage (
          commonArgs
          // {
            inherit cargoArtifacts;

            preFixup = ''
              gappsWrapperArgs+=(--prefix PATH : "${runtimePath}")
            '';

            postInstall = ''
              install -Dm644 ${./nix-regedit.desktop} \
                "$out/share/applications/nix-regedit.desktop"
            '';

            meta = with lib; {
              description = "A registry-editor style GUI for Nix flakes";
              mainProgram = "nix-regedit";
              license = licenses.gpl3Plus;
              platforms = platforms.linux;
            };
          }
        );
      in
      {
        packages = {
          inherit nix-regedit;
          default = nix-regedit;
        }
        // lib.optionalAttrs (binaryInfo != null && binaryInfo.system == system) {
          nix-regedit-binary = mkBinary { inherit system; };
        };

        apps.default = {
          type = "app";
          program = "${nix-regedit}/bin/nix-regedit";
        };

        apps.ci = {
          type = "app";
          program = "${
            pkgs.writeShellApplication {
              name = "ci";
              runtimeInputs = [ pkgs.nix ];
              text = ''
                exec nix flake check "$@"
              '';
            }
          }/bin/ci";
        };

        checks =
          import ./tests/light-nix.nix {
            inherit
              self
              pkgs
              lib
              system
              ;
          }
          // import ./tests/heavy-nix.nix { inherit self pkgs; }
          // {
            tests = nix-regedit;

            gui = nix-regedit.overrideAttrs (old: {
              nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.xvfb-run ];
              preCheck = (old.preCheck or "") + ''
                export XDG_RUNTIME_DIR="$(mktemp -d)"
              '';
              checkPhase = ''
                runHook preCheck
                xvfb-run -a cargo test --release --locked -- --include-ignored
                runHook postCheck
              '';
            });

            default = pkgs.runCommand "check-default" { } ''
              echo ${self.packages.${system}.default} >/dev/null
              echo ${self.checks.${system}.tests} >/dev/null
              echo ${self.checks.${system}.gui} >/dev/null
              touch $out
            '';

            hydra-jobs =
              assert builtins.attrNames self.hydraJobs == [ "x86_64-linux" ];
              assert self.hydraJobs.x86_64-linux ? full;
              pkgs.runCommand "check-hydra-jobs" { } ''
                touch $out
              '';
          };

        devShells.default = pkgs.mkShell {
          nativeBuildInputs =
            nativeBuildInputs
            ++ (with pkgs; [
              cargo
              rustc
              rustfmt
              clippy
              rust-analyzer
              mold
            ]);

          buildInputs =
            buildInputs
            ++ (with pkgs; [
              nix
              nixd
              nixfmt
            ]);

          RUST_SRC_PATH = pkgs.rustPlatform.rustLibSrc;
          RUSTFLAGS = "-C link-arg=-fuse-ld=mold";
        };
      }
    )
    // {
      hydraJobs = {
        x86_64-linux =
          let
            pkgs = nixpkgs.legacyPackages.x86_64-linux;
            lib = pkgs.lib;
            packageOutputs = lib.filterAttrs (_: lib.isDerivation) self.packages.x86_64-linux;
            nixosOutputs = lib.mapAttrs (_: config: config.config.system.build.toplevel) (
              lib.filterAttrs (
                _: config:
                let
                  toplevel = config.config.system.build.toplevel or null;
                in
                toplevel != null && toplevel.system == "x86_64-linux"
              ) (self.nixosConfigurations or { })
            );
            outputs = lib.mapAttrsToList (name: path: { inherit name path; }) (packageOutputs // nixosOutputs);
          in
          packageOutputs
          // lib.mapAttrs' (name: path: lib.nameValuePair "system-${name}" path) nixosOutputs
          // {
            full =
              (pkgs.linkFarm "nix-regedit-full" outputs)
              // {
                paths = builtins.map (output: output.path) outputs;
              };
            checks = self.checks.x86_64-linux;
          };
      };
      lib.mkBinary = mkBinary;
      nixosModules.default = import ./modules/nixos.nix self;
      nixosModules.nix-regedit = import ./modules/nixos.nix self;
    };
}
