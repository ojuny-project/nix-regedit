{
  self,
  pkgs,
  ...
}:
let
  aarch64 = self.packages.aarch64-linux.nix-regedit;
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
        nix-store --query --requisites ${aarch64} > closure
        grep -q "${aarch64}" closure
        touch $out
      '';
}
