{
  self,
  pkgs,
  ...
}:
let
  aarch64 = self.packages.aarch64-linux.nix-regedit;
  aarch64Closure = pkgs.closureInfo { rootPaths = [ aarch64 ]; };
in
{
  # INVENTORY: flake.12.5
  aarch64-build =
    pkgs.runCommand "check-nix-regedit-aarch64"
      {
        nativeBuildInputs = [ pkgs.nix ];
      }
      ''
        test "${aarch64.system}" = "aarch64-linux"
        test -x ${aarch64}/bin/nix-regedit
        grep -q "${aarch64}" ${aarch64Closure}/store-paths
        touch $out
      '';
}
