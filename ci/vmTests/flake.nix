{
  description = "nix-regedit VM tests CI target";

  inputs.target.url = "path:../..";
  inputs.nixpkgs.follows = "target/nixpkgs";

  outputs =
    { self, target, nixpkgs }:
    let
      # x86_64 only: the aarch64 package check needs the aarch64 builder.
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; };
      lib = pkgs.lib;
      vmTests = import ../../tests/heavy-nix.nix {
        self = target;
        inherit pkgs;
      };
    in
    {
      hydraJobs.x86_64-linux.full = pkgs.linkFarm "nix-regedit-vmTests-full-x86_64-linux" (
        lib.mapAttrsToList (name: path: { inherit name path; }) vmTests
      );
    };
}
