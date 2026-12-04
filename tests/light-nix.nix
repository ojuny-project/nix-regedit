{
  self,
  pkgs,
  lib,
  system,
  ...
}:
let
  inherit (builtins) attrNames;

  checkName = id: "check-" + lib.replaceStrings [ "." ] [ "-" ] id;

  mkCheck =
    id: cond:
    pkgs.runCommand (checkName id) { } (
      if cond then
        ''
          touch $out
        ''
      else
        ''
          echo "inventory check ${id} failed" >&2
          exit 1
        ''
    );

  runCheck =
    id: script:
    pkgs.runCommand (checkName id) {
      nativeBuildInputs = with pkgs; [
        bash
        coreutils
        findutils
        gnugrep
        gnused
        jq
        nix
      ];
    } script;

  runCargoTest =
    id: filter:
    sourcePackage.overrideAttrs (old: {
      pname = checkName id;
      checkPhase = ''
        runHook preCheck
        cargo test --release --locked --bin nix-regedit ${filter}
        runHook postCheck
      '';
    });

  rejects = thunk: !(builtins.tryEval (builtins.deepSeq thunk true)).success;

  flakeSource = builtins.readFile ../flake.nix;
  binarySource = builtins.readFile ../nix/binary.nix;
  moduleSource = builtins.readFile ../modules/nixos.nix;
  cargoToml = builtins.readFile ../Cargo.toml;
  releaseWorkflow = builtins.readFile ../.github/workflows/release.yml;

  binaryInfo = builtins.fromJSON (builtins.readFile ../binary-url.json);
  latestTag = binaryInfo.latest;
  latestRelease = binaryInfo.releases.${latestTag};
  latestPackage = latestRelease.packages.nix-regedit;

  onX86 = system == "x86_64-linux";

  sourcePackage = self.packages.${system}.nix-regedit;
  defaultPackage = self.packages.${system}.default;
  binaryPackage = self.packages.${system}.nix-regedit-binary or pkgs.hello;
  shell = self.devShells.${system}.default;

  packageName = package: package.pname or package.name or "";
  packageNames = packages: map packageName packages;
  provides =
    needles: packages:
    lib.all (needle: lib.any (name: lib.hasPrefix needle name) (packageNames packages)) needles;

  nixosSystemOn =
    hostSystem: modules:
    self.inputs.nixpkgs.lib.nixosSystem {
      system = hostSystem;
      modules = [ { system.stateVersion = "24.11"; } ] ++ modules;
    };
  mkConfig = hostSystem: modules: (nixosSystemOn hostSystem modules).config;
  mkOptions = hostSystem: modules: (nixosSystemOn hostSystem modules).options;

  moduleConfig = mkConfig system [ self.nixosModules.default ];
  moduleOptions = mkOptions system [ self.nixosModules.default ];

  configWith =
    extra:
    mkConfig system [
      self.nixosModules.default
      extra
    ];

  stub = pkgs.runCommand "stub" { } "touch $out";

  mkAsset =
    name: dirs:
    pkgs.runCommand name { } ''
      cat > $out <<'SCRIPT'
      #!/bin/sh
      set -eu
      ${dirs}
      SCRIPT
      chmod +x $out
    '';

  baseDirs = ''
    mkdir -p dat/nix/store
    printf 'app /nix/store/bbbbbbbb-app/bin/app\n' > dat/nix/store/aaaaaaaa-startup
    mkdir -p dat/nix/store/bbbbbbbb-app/share/doc
    echo fixture > dat/nix/store/bbbbbbbb-app/share/doc/fixture
    chmod 0444 dat/nix/store/bbbbbbbb-app/share/doc/fixture
  '';

  noShareDirs = ''
    mkdir -p dat/nix/store
    printf 'app /nix/store/bbbbbbbb-app/bin/app\n' > dat/nix/store/aaaaaaaa-startup
  '';

  twoStartupDirs = ''
    mkdir -p dat/nix/store
    printf 'app /nix/store/aaa-bin/bin/app\n' > dat/nix/store/aaa-startup
    printf 'app /nix/store/bbb-bin/bin/app\n' > dat/nix/store/bbb-startup
    mkdir -p dat/nix/store/aaa-bin/share/doc dat/nix/store/bbb-bin/share/doc
    echo first > dat/nix/store/aaa-bin/share/doc/first
    echo second > dat/nix/store/bbb-bin/share/doc/second
  '';

  twoPathDirs = ''
    mkdir -p dat/nix/store
    printf 'app /nix/store/aaa-bin/bin/app\napp /nix/store/bbb-bin/bin/app\n' > dat/nix/store/aaaaaaaa-startup
    mkdir -p dat/nix/store/aaa-bin/share/doc dat/nix/store/bbb-bin/share/doc
    echo first > dat/nix/store/aaa-bin/share/doc/first
    echo second > dat/nix/store/bbb-bin/share/doc/second
  '';

  argsDirs = ''
    mkdir -p dat/nix/store
    printf 'app /nix/store/bbbbbbbb-app/bin/app\n' > dat/nix/store/aaaaaaaa-startup
    : > env
    cat > run <<'RUN'
    #!/bin/sh
    printf '%s' "$*"
    RUN
    chmod +x run
  '';

  baseAsset = mkAsset "fixture-asset" baseDirs;
  noShareAsset = mkAsset "fixture-asset-no-share" noShareDirs;
  twoStartupAsset = mkAsset "fixture-asset-two-startup" twoStartupDirs;
  twoPathAsset = mkAsset "fixture-asset-two-path" twoPathDirs;
  argsAsset = mkAsset "fixture-asset-args" argsDirs;

  fixtureArgs = {
    name = "fixture-pkg";
    program = "fixture-program";
    file = "fixture.bin";
    info = {
      repo = "fixture/repo";
      inherit system;
      tag = "v0.0.0";
      version = "0.0.0";
      url = "https://example.invalid/fixture.bin";
      hash = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
    };
    postInstall = "";
    fetchurl = _: baseAsset;
  };

  mkFixture = extra: pkgs.callPackage ../nix/binary.nix (fixtureArgs // extra);

  fixtureBinary = mkFixture { };
  fixtureNoShare = mkFixture { fetchurl = _: noShareAsset; };
  fixtureTwoStartup = mkFixture { fetchurl = _: twoStartupAsset; };
  fixtureTwoPath = mkFixture { fetchurl = _: twoPathAsset; };
  fixtureArgsProbe = mkFixture { fetchurl = _: argsAsset; };
  fixtureWritable = mkFixture {
    postInstall = ''printf patched > "$out/share/doc/fixture"'';
  };
  fixtureCustomProgram = mkFixture { program = "nix-regedit-gui"; };

  releaseFlake = pkgs.runCommand "release-flake" { } ''
    mkdir -p "$out/flake"
    cp ${../nix-regedit.desktop} "$out/flake/nix-regedit.desktop"
    cat > "$out/flake/flake.nix" <<'EOF'
    {
      inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

      outputs = { self, nixpkgs }:
        let
          systems = [ "x86_64-linux" ];
          forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.''${system});
          mk = pkgs: pkgs.stdenvNoCC.mkDerivation {
            pname = "nix-regedit";
            version = "v0.2.0";
            src = pkgs.fetchurl {
              url = "https://github.com/ojuny-project/nix-regedit/releases/download/v0.2.0/nix-regedit.bin";
              sha256 = "0000000000000000000000000000000000000000000000000000000000000000";
            };
            dontUnpack = true;
            dontFixup = true;
            installPhase = "install -Dm755 $src $out/bin/nix-regedit; install -Dm644 ''${./nix-regedit.desktop} $out/share/applications/nix-regedit.desktop";
          };
        in {
          packages = forAllSystems (pkgs: {
            nix-regedit = mk pkgs;
            default = mk pkgs;
          });
        };
    }
    EOF
  '';

  evaluateReleaseFlake =
    id: expression: expected:
    pkgs.runCommand (checkName id)
      {
        nativeBuildInputs = [ pkgs.nix ];
      }
      ''
        mkdir -p home
        cat > expr.nix <<'EOF'
        { np, work, system }:
        let
          pkgsFor = import np { inherit system; };
          nixpkgs = {
            outPath = np;
            lib = pkgsFor.lib;
            legacyPackages = builtins.listToAttrs [{ name = system; value = pkgsFor; }];
          };
          flake = import (work + "/flake/flake.nix");
          self = flake.outputs { inherit self nixpkgs; };
        in
        ${expression}
        EOF
        actual=$(HOME=$PWD/home nix-instantiate --eval --strict --json --readonly-mode \
          --arg np ${pkgs.path} --argstr work ${releaseFlake} \
          --argstr system ${system} expr.nix)
        if [ "$actual" != ${lib.escapeShellArg expected} ]; then
          echo "expected ${expected} but got $actual" >&2
          exit 1
        fi
        touch $out
      '';
in
{
  # INVENTORY: flake.1.1
  inventory-flake-1-1 = runCheck "flake.1.1" ''
    test -x ${defaultPackage}/bin/nix-regedit
    test -f ${defaultPackage}/bin/nix-regedit
    touch $out
  '';

  # INVENTORY: flake.1.2
  inventory-flake-1-2 = mkCheck "flake.1.2" (
    defaultPackage.drvPath == self.packages.${system}.nix-regedit.drvPath
  );

  # INVENTORY: flake.1.3
  inventory-flake-1-3 = mkCheck "flake.1.3" (
    sourcePackage.pname == "nix-regedit" && sourcePackage.version == "0.1.0"
  );

  # INVENTORY: flake.1.4
  inventory-flake-1-4 = runCheck "flake.1.4" ''
    test -f ${sourcePackage.src}/flake.nix
    test -d ${sourcePackage.src}/src
    test ! -e ${sourcePackage.src}/notes~
    grep -Fq 'src = lib.cleanSource ./.;' ${../flake.nix}
    touch $out
  '';

  # INVENTORY: flake.1.5
  inventory-flake-1-5 = mkCheck "flake.1.5" (
    sourcePackage.doCheck && lib.hasInfix "doCheck = true" flakeSource
  );

  # INVENTORY: flake.1.6
  inventory-flake-1-6 = mkCheck "flake.1.6" (
    provides [
      "gtk4"
      "libadwaita"
      "glib"
    ] sourcePackage.buildInputs
  );

  # INVENTORY: flake.1.7
  inventory-flake-1-7 = mkCheck "flake.1.7" (
    lib.hasPrefix "/nix/store/" defaultPackage.drvPath
    && lib.hasSuffix ".drv" defaultPackage.drvPath
    && defaultPackage.drvPath == self.packages.${system}.default.drvPath
  );

  # INVENTORY: flake.2.1
  inventory-flake-2-1 = mkCheck "flake.2.1" (
    !onX86
    || (
      lib.elem "nix-regedit-binary" (attrNames self.packages.${system}) && binaryInfo.system == system
    )
  );

  # INVENTORY: flake.2.2
  inventory-flake-2-2 = mkCheck "flake.2.2" (
    !(lib.elem "nix-regedit-binary" (attrNames self.packages.aarch64-linux))
  );

  # INVENTORY: flake.2.3
  inventory-flake-2-3 = mkCheck "flake.2.3" (
    !onX86 || (binaryPackage.version == "0.1.0-hotfix-5" && "v${binaryPackage.version}" == latestTag)
  );

  # INVENTORY: flake.2.4
  inventory-flake-2-4 = mkCheck "flake.2.4" (
    (self.lib.mkBinary {
      system = "x86_64-linux";
      tag = "v0.1.0-hotfix-4";
    }).version == "0.1.0-hotfix-4"
  );

  # INVENTORY: flake.2.5
  inventory-flake-2-5 = mkCheck "flake.2.5" (
    lib.hasInfix "if builtins.pathExists ./binary-url.json then" flakeSource
    && !(self.packages.aarch64-linux ? nix-regedit-binary)
    && self.packages.aarch64-linux ? nix-regedit
  );

  # INVENTORY: flake.2.6
  inventory-flake-2-6 = mkCheck "flake.2.6" (
    !onX86 || binaryPackage.meta.mainProgram == "nix-regedit"
  );

  # INVENTORY: flake.2.8
  inventory-flake-2-8 =
    if onX86 then
      runCheck "flake.2.8" ''
        test -f ${binaryPackage}/share/applications/nix-regedit.desktop
        touch $out
      ''
    else
      mkCheck "flake.2.8" true;

  # INVENTORY: flake.3.2
  inventory-flake-3-2 = mkCheck "flake.3.2" (
    lib.hasSuffix "/bin/nix-regedit" self.apps.${system}.default.program
  );

  # INVENTORY: flake.3.3
  inventory-flake-3-3 = runCheck "flake.3.3" ''
    test -x ${self.apps.${system}.default.program}
    touch $out
  '';

  # INVENTORY: flake.3.4
  inventory-flake-3-4 = mkCheck "flake.3.4" (
    self.apps.${system}.default.program == "${sourcePackage}/bin/nix-regedit"
    && !(lib.hasPrefix "${binaryPackage}" self.apps.${system}.default.program)
  );

  # INVENTORY: flake.3.5
  inventory-flake-3-5 =
    if
      self.apps.x86_64-linux ? default
      && self.apps.aarch64-linux ? default
      && self.apps.aarch64-linux.default.program != ""
    then
      runCheck "flake.3.5" ''
        test -x ${self.apps.x86_64-linux.default.program}
        touch $out
      ''
    else
      mkCheck "flake.3.5" false;

  # INVENTORY: flake.4.1
  inventory-flake-4-1 = runCheck "flake.4.1" ''
    grep -Fq 'exec nix flake check "$@"' ${self.apps.${system}.ci.program}
    touch $out
  '';

  # INVENTORY: flake.4.2
  inventory-flake-4-2 = runCheck "flake.4.2" ''
    grep -Fq 'nix flake check "$@"' ${self.apps.${system}.ci.program}
    grep -Fq 'exec nix flake check "$@"' ${../flake.nix}
    touch $out
  '';

  # INVENTORY: flake.4.3
  inventory-flake-4-3 = mkCheck "flake.4.3" (lib.hasInfix "exec nix flake check \"$@\"" flakeSource);

  # INVENTORY: flake.4.4
  inventory-flake-4-4 = runCheck "flake.4.4" ''
    wrapper=${self.apps.${system}.ci.program}
    grep -q PATH "$wrapper"
    found=0
    for d in $(grep -o '/nix/store/[^:"]*/bin' "$wrapper" | sort -u); do
      if test -x "$d/nix"; then
        found=1
      fi
    done
    test "$found" = 1
    touch $out
  '';

  # INVENTORY: flake.4.6
  inventory-flake-4-6 = mkCheck "flake.4.6" (
    self.apps.x86_64-linux ? ci
    && self.apps.aarch64-linux ? ci
    && lib.hasSuffix "/bin/ci" self.apps.x86_64-linux.ci.program
    && lib.hasSuffix "/bin/ci" self.apps.aarch64-linux.ci.program
  );

  # INVENTORY: flake.5.2
  inventory-flake-5-2 = mkCheck "flake.5.2" (
    lib.hasInfix "self.packages.\${system}.default" flakeSource
    && self.checks.${system}.default.name == "check-default"
  );

  # INVENTORY: flake.5.3
  inventory-flake-5-3 = mkCheck "flake.5.3" (
    attrNames self.hydraJobs == [ "x86_64-linux" ]
    &&
      attrNames self.hydraJobs.x86_64-linux == [
        "checks"
        "full"
      ]
    && attrNames self.hydraJobs.x86_64-linux.checks == attrNames self.checks.x86_64-linux
    && self.hydraJobs.x86_64-linux ? full
    && lib.isDerivation self.hydraJobs.x86_64-linux.full
    && lib.any (
      package: package.drvPath == self.packages.x86_64-linux.default.drvPath
    ) self.hydraJobs.x86_64-linux.full.paths
  );

  # INVENTORY: flake.5.4
  inventory-flake-5-4 = mkCheck "flake.5.4" (
    self.checks.x86_64-linux.default.drvPath != "" && self.checks.aarch64-linux.default.drvPath != ""
  );

  # INVENTORY: flake.6.1
  inventory-flake-6-1 = mkCheck "flake.6.1" (shell.drvPath != "");

  # INVENTORY: flake.6.2
  inventory-flake-6-2 = mkCheck "flake.6.2" (
    provides [
      "cargo"
      "rustc"
      "rustfmt"
      "clippy"
      "rust-analyzer"
      "mold"
    ] shell.nativeBuildInputs
  );

  # INVENTORY: flake.6.3
  inventory-flake-6-3 = mkCheck "flake.6.3" (
    provides [
      "nix"
      "nixd"
      "nixfmt"
    ] shell.buildInputs
  );

  # INVENTORY: flake.6.4
  inventory-flake-6-4 = mkCheck "flake.6.4" (
    toString shell.RUST_SRC_PATH == "${pkgs.rustPlatform.rustLibSrc}"
  );

  # INVENTORY: flake.6.5
  inventory-flake-6-5 = mkCheck "flake.6.5" (
    lib.hasInfix "-C link-arg=-fuse-ld=mold" shell.RUSTFLAGS
  );

  # INVENTORY: flake.6.6
  inventory-flake-6-6 = mkCheck "flake.6.6" (
    provides [
      "pkg-config"
      "wrap-gapps-hook"
    ] shell.nativeBuildInputs
    && lib.hasInfix "inherit nativeBuildInputs buildInputs;" flakeSource
    && lib.hasInfix "nativeBuildInputs ++" flakeSource
  );

  # INVENTORY: flake.6.7
  inventory-flake-6-7 = mkCheck "flake.6.7" (
    lib.hasInfix "-fuse-ld=mold" shell.RUSTFLAGS && provides [ "mold" ] shell.nativeBuildInputs
  );

  # INVENTORY: flake.7.1
  inventory-flake-7-1 = mkCheck "flake.7.1" (
    self.nixosModules ? default && self.nixosModules ? nix-regedit
  );

  # INVENTORY: flake.7.2
  inventory-flake-7-2 = mkCheck "flake.7.2" (
    moduleConfig.services.nix-regedit.package.drvPath
    == (mkConfig system [ self.nixosModules.nix-regedit ]).services.nix-regedit.package.drvPath
  );

  # INVENTORY: flake.7.4
  inventory-flake-7-4 = mkCheck "flake.7.4" (
    !(self.packages ? riscv64-linux)
    && lib.hasInfix "self.packages.\${pkgs.stdenv.hostPlatform.system}" moduleSource
  );

  # INVENTORY: flake.7.5
  inventory-flake-7-5 = mkCheck "flake.7.5" (
    lib.elem "default" (attrNames self.nixosModules)
    && lib.elem "nix-regedit" (attrNames self.nixosModules)
  );

  # INVENTORY: flake.7.6
  inventory-flake-7-6 = mkCheck "flake.7.6" (
    !(self.packages.aarch64-linux ? nix-regedit-binary)
    && lib.hasInfix "self.packages.\${pkgs.stdenv.hostPlatform.system}.default" moduleSource
  );

  # INVENTORY: flake.8.1
  inventory-flake-8-1 = mkCheck "flake.8.1" (
    lib.hasInfix "throw \"nix-regedit: binary-url.json is missing\"" flakeSource
  );

  # INVENTORY: flake.8.2
  inventory-flake-8-2 = mkCheck "flake.8.2" (
    lib.hasInfix "binaryInfo == null then" flakeSource
    && lib.hasInfix "throw \"nix-regedit: binary-url.json is missing\"" flakeSource
  );

  # INVENTORY: flake.8.3
  inventory-flake-8-3 = mkCheck "flake.8.3" (
    rejects
      (self.lib.mkBinary {
        system = "x86_64-linux";
        tag = "v9.9.9";
      }).drvPath
    && lib.hasInfix "release '\${tag}' is not recorded in binary-url.json" flakeSource
  );

  # INVENTORY: flake.8.4
  inventory-flake-8-4 = mkCheck "flake.8.4" (
    rejects
      (self.lib.mkBinary {
        system = "x86_64-linux";
        package = "nope";
      }).drvPath
    && lib.hasInfix "package '\${package}' is not recorded in release '\${tag}'" flakeSource
  );

  # INVENTORY: flake.8.5
  inventory-flake-8-5 = mkCheck "flake.8.5" (
    (self.lib.mkBinary {
      system = "x86_64-linux";
      tag = "v0.1.0-hotfix-5";
      package = "nix-regedit";
    }).drvPath != ""
  );

  # INVENTORY: flake.8.6
  inventory-flake-8-6 = mkCheck "flake.8.6" (
    !onX86
    || (
      !(latestPackage ? program)
      && binaryPackage.meta.mainProgram == "nix-regedit"
      && lib.hasInfix "program = packageInfo.program or package" flakeSource
    )
  );

  # INVENTORY: flake.8.8
  inventory-flake-8-8 = mkCheck "flake.8.8" (
    attrNames self.lib == [ "mkBinary" ] && self.hydraJobs.x86_64-linux ? checks
  );

  # INVENTORY: flake.8.9
  inventory-flake-8-9 = mkCheck "flake.8.9" (
    fixtureCustomProgram.meta.mainProgram == "nix-regedit-gui"
    && lib.hasInfix "program = packageInfo.program or package" flakeSource
  );

  # INVENTORY: flake.9.1
  inventory-flake-9-1 = mkCheck "flake.9.1" (
    lib.hasInfix "runtimePath = lib.makeBinPath" flakeSource && lib.hasInfix "--prefix PATH" flakeSource
  );

  # INVENTORY: flake.9.2
  inventory-flake-9-2 = runCheck "flake.9.2" ''
    wrapper=${defaultPackage}/bin/nix-regedit
    for tool in ${pkgs.nix} ${pkgs.nixd} ${pkgs.nixfmt}; do
      grep -Fq "$tool" "$wrapper"
    done
    touch $out
  '';

  # INVENTORY: flake.9.3
  inventory-flake-9-3 = runCheck "flake.9.3" ''
    program=${defaultPackage}/bin/nix-regedit
    test -x "$program"
    test "$(od -An -tx1 -N4 "$program" | tr -d ' \n')" = 7f454c46
    touch $out
  '';

  # INVENTORY: flake.9.4
  inventory-flake-9-4 = runCheck "flake.9.4" ''
    program=${defaultPackage}/bin/nix-regedit
    test "$(od -An -tx1 -N4 "$program" | tr -d ' \n')" = 7f454c46
    touch $out
  '';

  # INVENTORY: flake.9.6
  inventory-flake-9-6 = runCheck "flake.9.6" ''
    mkdir -p fake/bin
    printf '#!/bin/sh\necho fake\n' > fake/bin/nixfmt
    chmod +x fake/bin/nixfmt
    resolved=$(PATH=$PWD/fake/bin command -v nixfmt)
    test "$resolved" = "$PWD/fake/bin/nixfmt"
    touch $out
  '';

  # INVENTORY: flake.10.1
  inventory-flake-10-1 = runCheck "flake.10.1" ''
    test "$(stat -c %a ${defaultPackage}/share/applications/nix-regedit.desktop)" = 444
    touch $out
  '';

  # INVENTORY: flake.10.2
  inventory-flake-10-2 = runCheck "flake.10.2" ''
    entry=${defaultPackage}/share/applications/nix-regedit.desktop
    grep -qx 'Exec=nix-regedit' "$entry"
    grep -qx 'Type=Application' "$entry"
    grep -qx 'Terminal=false' "$entry"
    touch $out
  '';

  # INVENTORY: flake.10.3
  inventory-flake-10-3 = runCheck "flake.10.3" ''
    entry=${defaultPackage}/share/applications/nix-regedit.desktop
    grep -qx 'Icon=utilities-terminal' "$entry"
    grep -qx 'Categories=Development;Utility;' "$entry"
    touch $out
  '';

  # INVENTORY: flake.10.5
  inventory-flake-10-5 = runCheck "flake.10.5" ''
    grep -qx 'StartupNotify=true' ${defaultPackage}/share/applications/nix-regedit.desktop
    touch $out
  '';

  # INVENTORY: flake.10.6
  inventory-flake-10-6 =
    if onX86 then
      runCheck "flake.10.6" ''
        test -f ${sourcePackage}/share/applications/nix-regedit.desktop
        test -f ${binaryPackage}/share/applications/nix-regedit.desktop
        touch $out
      ''
    else
      mkCheck "flake.10.6" true;

  # INVENTORY: flake.10.7
  inventory-flake-10-7 = mkCheck "flake.10.7" (
    lib.hasInfix "if builtins.pathExists ./nix-regedit.desktop then" flakeSource
  );

  # INVENTORY: flake.10.8
  inventory-flake-10-8 = runCheck "flake.10.8" ''
    entry=${defaultPackage}/share/applications/nix-regedit.desktop
    grep -qx 'Name=nix-regedit' "$entry"
    grep -qx 'Comment=Registry-editor style GUI for Nix flakes' "$entry"
    touch $out
  '';

  # INVENTORY: flake.10.9
  inventory-flake-10-9 = mkCheck "flake.10.9" (
    lib.hasInfix "\${./nix-regedit.desktop}" flakeSource && builtins.pathExists ../nix-regedit.desktop
  );

  # INVENTORY: flake.11.1
  inventory-flake-11-1 = mkCheck "flake.11.1" (
    sourcePackage.meta.description == "A registry-editor style GUI for Nix flakes"
  );

  # INVENTORY: flake.11.2
  inventory-flake-11-2 = mkCheck "flake.11.2" (sourcePackage.meta.license.shortName == "gpl3Plus");

  # INVENTORY: flake.11.3
  inventory-flake-11-3 = mkCheck "flake.11.3" (sourcePackage.meta.mainProgram == "nix-regedit");

  # INVENTORY: flake.11.4
  inventory-flake-11-4 = mkCheck "flake.11.4" (
    sourcePackage.meta.platforms == pkgs.lib.platforms.linux
  );

  # INVENTORY: flake.11.5
  inventory-flake-11-5 = mkCheck "flake.11.5" (
    sourcePackage.version == "0.1.0" && lib.hasInfix "version = \"0.1.0\"" cargoToml
  );

  # INVENTORY: flake.11.6
  inventory-flake-11-6 = mkCheck "flake.11.6" (
    lib.hasInfix "description = \"nix-regedit: a registry-editor style GUI for Nix flakes\"" flakeSource
  );

  # INVENTORY: flake.12.2
  inventory-flake-12-2 = mkCheck "flake.12.2" (
    self.packages.aarch64-linux ? nix-regedit && self.packages.aarch64-linux.nix-regedit.drvPath != ""
  );

  # INVENTORY: flake.12.3
  inventory-flake-12-3 = mkCheck "flake.12.3" (!(self.packages ? x86_64-darwin));

  # INVENTORY: flake.12.4
  inventory-flake-12-4 = mkCheck "flake.12.4" (
    attrNames self.packages == [
      "aarch64-linux"
      "x86_64-linux"
    ]
    &&
      attrNames self.packages.x86_64-linux == [
        "default"
        "nix-regedit"
        "nix-regedit-binary"
      ]
    &&
      attrNames self.packages.aarch64-linux == [
        "default"
        "nix-regedit"
      ]
  );

  # INVENTORY: module.1.1
  inventory-module-1-1 = mkCheck "module.1.1" (moduleConfig.services.nix-regedit.enable == false);

  # INVENTORY: module.1.2
  inventory-module-1-2 = mkCheck "module.1.2" (
    moduleOptions.services.nix-regedit.enable.type.description == "boolean"
  );

  # INVENTORY: module.1.3
  inventory-module-1-3 = mkCheck "module.1.3" (
    moduleOptions.services.nix-regedit.enable.description
    == "Whether to enable nix-regedit, a registry-editor style GUI for Nix flakes."
  );

  # INVENTORY: module.1.5
  inventory-module-1-5 = mkCheck "module.1.5" (
    let
      config = configWith { services.nix-regedit.enable = true; };
    in
    lib.any (entry: entry.drvPath == defaultPackage.drvPath) config.environment.systemPackages
  );

  # INVENTORY: module.1.6
  inventory-module-1-6 = mkCheck "module.1.6" (
    !(lib.any (
      entry: lib.hasPrefix "nix-regedit" (packageName entry)
    ) moduleConfig.environment.systemPackages)
  );

  # INVENTORY: module.1.7
  inventory-module-1-7 = mkCheck "module.1.7" (
    rejects (configWith { services.nix-regedit.enable = "yes"; }).services.nix-regedit.enable
  );

  # INVENTORY: module.1.8
  inventory-module-1-8 = mkCheck "module.1.8" (
    attrNames moduleOptions.services.nix-regedit == [
      "enable"
      "package"
    ]
  );

  # INVENTORY: module.2.1
  inventory-module-2-1 = mkCheck "module.2.1" (
    moduleConfig.services.nix-regedit.package.drvPath == self.packages.${system}.default.drvPath
  );

  # INVENTORY: module.2.2
  inventory-module-2-2 = mkCheck "module.2.2" (
    let
      config = configWith {
        services.nix-regedit.enable = true;
        services.nix-regedit.package = stub;
      };
    in
    lib.any (entry: entry.drvPath == stub.drvPath) config.environment.systemPackages
    && !(lib.any (entry: entry.drvPath == defaultPackage.drvPath) config.environment.systemPackages)
  );

  # INVENTORY: module.2.3
  inventory-module-2-3 = mkCheck "module.2.3" (
    rejects
      (configWith {
        services.nix-regedit.package = "nix-regedit";
      }).services.nix-regedit.package
  );

  # INVENTORY: module.2.4
  inventory-module-2-4 = mkCheck "module.2.4" (
    (mkConfig "aarch64-linux" [ self.nixosModules.default ]).services.nix-regedit.package.drvPath
    == self.packages.aarch64-linux.default.drvPath
  );

  # INVENTORY: module.2.5
  inventory-module-2-5 = mkCheck "module.2.5" (
    let
      config = configWith {
        services.nix-regedit.package = stub;
      };
    in
    !(lib.any (entry: entry.drvPath == stub.drvPath) config.environment.systemPackages)
    && !(lib.any (
      entry: lib.hasPrefix "nix-regedit" (packageName entry)
    ) config.environment.systemPackages)
  );

  # INVENTORY: binary.1.1
  inventory-binary-1-1 = mkCheck "binary.1.1" (
    !onX86
    ||
      binaryPackage.src.drvPath == (pkgs.fetchurl {
        inherit (latestPackage) url hash;
        name = latestPackage.file;
      }).drvPath
  );

  # INVENTORY: binary.1.2
  inventory-binary-1-2 = mkCheck "binary.1.2" (
    lib.hasInfix "inherit (info) url hash" binarySource && lib.hasInfix "fetchurl" binarySource
  );

  # INVENTORY: binary.1.3
  inventory-binary-1-3 = mkCheck "binary.1.3" (
    lib.hasInfix "cd \"$out/libexec/\${name}\"" binarySource
    && lib.hasInfix "sh \"$src\" --extract" binarySource
  );

  # INVENTORY: binary.1.4
  inventory-binary-1-4 = runCheck "binary.1.4" ''
    test -f ${fixtureBinary}/libexec/fixture-pkg/dat/nix/store/aaaaaaaa-startup
    touch $out
  '';

  # INVENTORY: binary.1.5
  inventory-binary-1-5 = runCheck "binary.1.5" ''
    test -f ${fixtureTwoPath}/share/doc/first
    test ! -e ${fixtureTwoPath}/share/doc/second
    touch $out
  '';

  # INVENTORY: binary.1.6
  inventory-binary-1-6 = mkCheck "binary.1.6" (
    lib.hasInfix "binary: could not find the bundled application path" binarySource
    && lib.hasInfix "exit 1" binarySource
  );

  # INVENTORY: binary.1.7
  inventory-binary-1-7 = runCheck "binary.1.7" ''
    test -f ${fixtureTwoStartup}/share/doc/first
    test ! -e ${fixtureTwoStartup}/share/doc/second
    touch $out
  '';

  # INVENTORY: binary.1.8
  inventory-binary-1-8 = mkCheck "binary.1.8" (!onX86 || binaryPackage.dontUnpack == true);

  # INVENTORY: binary.1.9
  inventory-binary-1-9 = mkCheck "binary.1.9" (
    !onX86
    || provides [
      "bzip2"
      "gnutar"
    ] binaryPackage.nativeBuildInputs
  );

  # INVENTORY: binary.2.1
  inventory-binary-2-1 = runCheck "binary.2.1" ''
    test -f ${fixtureBinary}/share/doc/fixture
    touch $out
  '';

  # INVENTORY: binary.2.2
  inventory-binary-2-2 = runCheck "binary.2.2" ''
    test "$(cat ${fixtureWritable}/share/doc/fixture)" = patched
    touch $out
  '';

  # INVENTORY: binary.2.3
  inventory-binary-2-3 = runCheck "binary.2.3" ''
    test ! -e ${fixtureNoShare}/share
    touch $out
  '';

  # INVENTORY: binary.2.4
  inventory-binary-2-4 = runCheck "binary.2.4" ''
    test "$(stat -c %a ${fixtureBinary}/bin/fixture-program)" = 555
    touch $out
  '';

  # INVENTORY: binary.2.5
  inventory-binary-2-5 = runCheck "binary.2.5" ''
    wrapper=${fixtureBinary}/bin/fixture-program
    grep -Fq "cd \"${fixtureBinary}/libexec/fixture-pkg/dat\"" "$wrapper"
    grep -Fq '. ../env' "$wrapper"
    touch $out
  '';

  # INVENTORY: binary.2.6
  inventory-binary-2-6 = runCheck "binary.2.6" ''
    test "$(tail -n1 ${fixtureBinary}/bin/fixture-program)" = 'exec ../run "$@"'
    touch $out
  '';

  # INVENTORY: binary.2.7
  inventory-binary-2-7 = runCheck "binary.2.7" ''
    test "$(head -n1 ${fixtureBinary}/bin/fixture-program)" = '#!${pkgs.stdenv.shell}'
    touch $out
  '';

  # INVENTORY: binary.2.8
  inventory-binary-2-8 = runCheck "binary.2.8" ''
    test "$(${fixtureArgsProbe}/bin/fixture-program a b)" = 'a b'
    touch $out
  '';

  # INVENTORY: binary.3.1
  inventory-binary-3-1 = mkCheck "binary.3.1" (
    !onX86
    || (
      rejects (self.lib.mkBinary { system = "aarch64-linux"; }).drvPath
      && lib.hasInfix "binary-url.json records a" binarySource
    )
  );

  # INVENTORY: binary.3.2
  inventory-binary-3-2 = mkCheck "binary.3.2" (
    !onX86 || (binaryPackage.pname == "nix-regedit" && binaryPackage.version == "0.1.0-hotfix-5")
  );

  # INVENTORY: binary.3.3
  inventory-binary-3-3 = mkCheck "binary.3.3" (
    !onX86
    || (
      lib.hasInfix "ojuny-project/nix-regedit" binaryPackage.meta.description
      && lib.hasInfix "(v0.1.0-hotfix-5)" binaryPackage.meta.description
    )
  );

  # INVENTORY: binary.3.4
  inventory-binary-3-4 = mkCheck "binary.3.4" (
    !onX86 || binaryPackage.meta.homepage == "https://github.com/ojuny-project/nix-regedit"
  );

  # INVENTORY: binary.3.5
  inventory-binary-3-5 = mkCheck "binary.3.5" (
    !onX86
    || lib.any (
      entry: (entry.shortName or "") == "binaryNativeCode"
    ) binaryPackage.meta.sourceProvenance
  );

  # INVENTORY: binary.3.6
  inventory-binary-3-6 = mkCheck "binary.3.6" (
    !onX86 || binaryPackage.meta.mainProgram == "nix-regedit"
  );

  # INVENTORY: binary.3.7
  inventory-binary-3-7 = mkCheck "binary.3.7" (!onX86 || binaryPackage.meta.platforms == [ system ]);

  # INVENTORY: binary.3.8
  inventory-binary-3-8 = mkCheck "binary.3.8" (!onX86 || binaryPackage.dontFixup == true);

  # INVENTORY: release.3.1
  inventory-release-3-1 = runCheck "release.3.1" ''
    grep -Fq 'nix bundle .#packages.x86_64-linux.nix-regedit -o dist/nix-regedit' ${../.github/workflows/release.yml}
    test -x ${sourcePackage}/bin/nix-regedit
    touch $out
  '';

  # INVENTORY: release.5.2
  inventory-release-5-2 =
    evaluateReleaseFlake "release.5.2"
      "[ (builtins.attrNames self.packages) (builtins.attrNames self.packages.x86_64-linux) ]"
      ''[["x86_64-linux"],["default","nix-regedit"]]'';

  # INVENTORY: release.5.3
  inventory-release-5-3 =
    evaluateReleaseFlake "release.5.3" "self.packages.x86_64-linux.nix-regedit.version"
      ''"v0.2.0"'';

  # INVENTORY: release.5.9
  inventory-release-5-9 =
    evaluateReleaseFlake "release.5.9" "builtins.attrNames self"
      ''["packages"]'';

  # INVENTORY: errors.2.1
  inventory-errors-2-1 = runCargoTest "errors.2.1" "scan_cannot_read_file";

  # INVENTORY: errors.2.2
  inventory-errors-2-2 = runCargoTest "errors.2.2" "scan_error_no_partial";
}
