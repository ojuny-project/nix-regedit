# nix-regedit CI targets

`ci/build` aggregates every derivation in `packages.<system>`.
`ci/checks` runs the product compiler checks plus the checks in
`tests/light-nix.nix`. `ci/vmTests` runs the checks in `tests/heavy-nix.nix`.

Both target flakes expose one job per system: `hydraJobs.<system>.full` for
`x86_64-linux` and `aarch64-linux`.

## Run locally

Build the aggregate from inside the target directory:

```sh
cd ci/build
nix build .#hydraJobs.x86_64-linux.full
```

```sh
cd ci/checks
nix build .#hydraJobs.x86_64-linux.full
```

Use `aarch64-linux` in place of `x86_64-linux` for the other system. An aarch64
build needs an aarch64 builder in `nix.buildMachines`; evaluation does not.

## Check the target shape without building

```sh
nix eval --option allow-import-from-derivation true --option pure-eval true \
  --option flake-registry "" --no-write-lock-file \
  "git+file://$PWD?dir=ci/build#hydraJobs" --apply builtins.attrNames
```

```sh
nix eval --option allow-import-from-derivation true --option pure-eval true \
  --option flake-registry "" --no-write-lock-file \
  "git+file://$PWD?dir=ci/checks#hydraJobs" --apply builtins.attrNames
```

The result is `[ "aarch64-linux" "x86_64-linux" ]`.

## Lock file

`ci/<target>/flake.lock` is generated once with `nix flake lock` inside the
target directory. It locks `target` to `path:../..` with no `narHash`, `rev` or
`lastModified`, so a parent source change stays visible without a lock update.
Do not run `nix flake update` and do not edit the lock.
