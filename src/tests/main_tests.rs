use super::*;
use crate::test_support::{env_lock, is_root, TempDir, VarGuard};

#[test]
fn type_cell_shows_the_import_origin() {
    assert_eq!(
        type_cell("boolean", Some("hardware.cpu")),
        "boolean · from hardware.cpu"
    );
}

#[test]
fn type_cell_omits_a_missing_origin() {
    assert_eq!(type_cell("boolean", None), "boolean");
    assert_eq!(type_cell("boolean", Some("")), "boolean");
}

#[test]
#[ignore = "needs a display; run with `cargo test -- --ignored`"]
fn contents_columns_keep_the_type_column_resizable_at_the_default_width() {
    if gtk::init().is_err() {
        eprintln!("skipping column layout check: no display");
        return;
    }
    let store = gtk::TreeStore::new(&[
        glib::Type::STRING,
        glib::Type::STRING,
        glib::Type::STRING,
        glib::Type::STRING,
    ]);
    let view = gtk::TreeView::builder().model(&store).build();
    contents_columns(&view);

    let name = view.column(0).unwrap();
    let kind = view.column(1).unwrap();
    assert!(name.expands(), "the Name column must keep the free space");
    assert!(!kind.expands(), "the Type column must not expand");
    assert!(kind.is_resizable());
    assert!(kind.min_width() >= 220);

    let window = gtk::Window::new();
    window.set_default_size(1200, 400);
    window.set_child(Some(&view));
    window.present();
    let context = glib::MainContext::default();
    while context.iteration(false) {}

    assert!(
        kind.width() >= 220,
        "the Type column shrank below its minimum: {}",
        kind.width()
    );
    window.close();
}

// INVENTORY: gui.13.1
#[test]
fn suppress_sets_flag() {
    let cell = Cell::new(false);
    let _guard = Suppress::new(&cell);
    assert!(cell.get());
}

// INVENTORY: gui.13.2
#[test]
fn suppress_restores_previous() {
    let cell = Cell::new(false);
    {
        let _guard = Suppress::new(&cell);
        assert!(cell.get());
    }
    assert!(!cell.get());
}

// INVENTORY: gui.13.3
#[test]
fn suppress_nested() {
    let cell = Cell::new(false);
    let outer = Suppress::new(&cell);
    {
        let _inner = Suppress::new(&cell);
        assert!(cell.get());
    }
    assert!(cell.get());
    drop(outer);
    assert!(!cell.get());
}

// INVENTORY: discover.1.1
#[test]
fn discovers_under_home_repos() {
    let _lock = env_lock();
    let dir = TempDir::new("discover-home");
    dir.write("repos/a/flake.nix", "");
    let _home = VarGuard::set("HOME", dir.path().to_str().unwrap());
    let root = dirs_home().join("repos");
    assert_eq!(root, dir.path().join("repos"));
    assert_eq!(discover_flakes(&root), vec![dir.path().join("repos/a")]);
}

// INVENTORY: discover.1.2
#[test]
fn ignores_other_env() {
    let _lock = env_lock();
    let dir = TempDir::new("discover-env");
    dir.write("repos/a/flake.nix", "");
    let _home = VarGuard::set("HOME", dir.path().to_str().unwrap());
    let _override = VarGuard::set("NIX_REGEDIT_ROOT", "/tmp/nope");
    let expected = vec![dir.path().join("repos/a")];
    let found = discover_flakes(&dirs_home().join("repos"));
    assert_eq!(found, expected);
}

// INVENTORY: discover.1.3
#[test]
fn missing_root_empty() {
    let dir = TempDir::new("discover-file");
    let root = dir.write("repos", "not a directory");
    assert!(discover_flakes(&root).is_empty());
}

// INVENTORY: discover.1.5
#[test]
fn dirs_home_empty() {
    let _lock = env_lock();
    let _home = VarGuard::unset("HOME");
    assert_eq!(dirs_home(), PathBuf::new());
    assert_eq!(dirs_home().join("repos"), PathBuf::from("repos"));
}

// INVENTORY: discover.2.1
#[test]
fn discovers_depth_zero() {
    let dir = TempDir::new("discover-depth0");
    dir.write("flake.nix", "");
    assert!(discover_flakes(dir.path()).contains(&dir.path().to_path_buf()));
}

// INVENTORY: discover.2.2
#[test]
fn discovers_depth_one() {
    let dir = TempDir::new("discover-depth1");
    dir.write("x/flake.nix", "");
    assert!(discover_flakes(dir.path()).contains(&dir.file("x")));
}

// INVENTORY: discover.2.3
#[test]
fn discovers_depth_two() {
    let dir = TempDir::new("discover-depth2");
    dir.write("x/y/flake.nix", "");
    assert!(discover_flakes(dir.path()).contains(&dir.file("x/y")));
}

// INVENTORY: discover.2.4
#[test]
fn discovers_depth_three() {
    let dir = TempDir::new("discover-depth3");
    dir.write("x/y/z/flake.nix", "");
    assert!(discover_flakes(dir.path()).contains(&dir.file("x/y/z")));
}

// INVENTORY: discover.2.5
#[test]
fn stops_at_depth_three() {
    let dir = TempDir::new("discover-depth4");
    dir.write("x/y/z/w/flake.nix", "");
    assert!(!discover_flakes(dir.path()).contains(&dir.file("x/y/z/w")));
}

// INVENTORY: discover.2.6
#[test]
fn skips_unreadable_dir() {
    if is_root() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("discover-unreadable");
    dir.write("ok/flake.nix", "");
    let blocked = dir.mkdir("blocked");
    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let found = discover_flakes(dir.path());
    assert!(found.contains(&dir.file("ok")));
    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o755)).unwrap();
}

// INVENTORY: discover.2.7
#[test]
fn ignores_flake_dir() {
    let dir = TempDir::new("discover-flake-dir");
    dir.write("flake.nix/inner.nix", "");
    assert!(discover_flakes(dir.path()).is_empty());
}

// INVENTORY: discover.3.1
#[test]
fn skips_dot_dir() {
    let dir = TempDir::new("discover-dot");
    dir.write(".hidden/flake.nix", "");
    assert!(discover_flakes(dir.path()).is_empty());
}

// INVENTORY: discover.3.2
#[test]
fn skips_target() {
    let dir = TempDir::new("discover-target");
    dir.write("target/flake.nix", "");
    assert!(discover_flakes(dir.path()).is_empty());
}

// INVENTORY: discover.3.3
#[test]
fn skips_result() {
    let dir = TempDir::new("discover-result");
    dir.write("result/flake.nix", "");
    assert!(discover_flakes(dir.path()).is_empty());
}

// INVENTORY: discover.3.4
#[test]
fn skips_node_modules() {
    let dir = TempDir::new("discover-node-modules");
    dir.write("node_modules/flake.nix", "");
    assert!(discover_flakes(dir.path()).is_empty());
}

// INVENTORY: discover.3.5
#[test]
fn skips_git() {
    let dir = TempDir::new("discover-git");
    dir.write(".git/flake.nix", "");
    assert!(discover_flakes(dir.path()).is_empty());
}

// INVENTORY: discover.3.6
#[test]
fn skips_direnv() {
    let dir = TempDir::new("discover-direnv");
    dir.write(".direnv/flake.nix", "");
    assert!(discover_flakes(dir.path()).is_empty());
}

// INVENTORY: discover.3.7
#[test]
fn skips_excluded_at_depth() {
    let dir = TempDir::new("discover-target-depth");
    dir.write("a/b/target/flake.nix", "");
    assert!(discover_flakes(dir.path()).is_empty());
}

// INVENTORY: discover.3.8
#[test]
fn skips_flake_under_target() {
    let dir = TempDir::new("discover-target-sub");
    dir.write("target/sub/flake.nix", "");
    assert!(discover_flakes(dir.path()).is_empty());
}

// INVENTORY: discover.4.1
#[test]
fn sorts_flakes() {
    let dir = TempDir::new("discover-sort");
    dir.write("repos/b/flake.nix", "");
    dir.write("repos/a/flake.nix", "");
    dir.write("repos/c/flake.nix", "");
    assert_eq!(
        discover_flakes(&dir.file("repos")),
        vec![
            dir.file("repos/a"),
            dir.file("repos/b"),
            dir.file("repos/c")
        ]
    );
}

// INVENTORY: discover.4.2
#[test]
fn symlink_alias_not_collapsed() {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new("discover-symlink");
    dir.write("repos/real/flake.nix", "");
    symlink(dir.file("repos/real"), dir.file("repos/alias")).unwrap();
    let found = discover_flakes(&dir.file("repos"));
    assert!(found.contains(&dir.file("repos/alias")));
    assert!(found.contains(&dir.file("repos/real")));
}

// INVENTORY: nixd.1.1
#[test]
fn nixd_args_nixos() {
    let (target, path) = nixd_args(
        &[
            "nixosConfigurations".to_string(),
            "host".to_string(),
            "services".to_string(),
            "x".to_string(),
        ],
        &[],
    );
    assert_eq!(target, "nixos:host");
    assert_eq!(path, "services.x");
}

// INVENTORY: nixd.1.2
#[test]
fn nixd_args_home() {
    let (target, path) = nixd_args(
        &[
            "homeConfigurations".to_string(),
            "user".to_string(),
            "services".to_string(),
            "x".to_string(),
        ],
        &[],
    );
    assert_eq!(target, "home:user");
    assert_eq!(path, "services.x");
}

// INVENTORY: nixd.1.3
#[test]
fn nixd_args_darwin() {
    let (target, path) = nixd_args(
        &[
            "darwinConfigurations".to_string(),
            "host".to_string(),
            "services".to_string(),
            "x".to_string(),
        ],
        &[],
    );
    assert_eq!(target, "darwin:host");
    assert_eq!(path, "services.x");
}

// INVENTORY: nixd.1.4
#[test]
fn nixd_args_modules() {
    let (target, path) = nixd_args(
        &[
            "modules".to_string(),
            "nixos".to_string(),
            "base".to_string(),
            "services".to_string(),
            "x".to_string(),
        ],
        &["nixos:h".to_string()],
    );
    assert_eq!(target, "nixos:h");
    assert_eq!(path, "services.x");
}

// INVENTORY: nixd.1.5
#[test]
fn nixd_args_other() {
    let (target, path) = nixd_args(
        &["packages".to_string(), "x".to_string(), "y".to_string()],
        &["nixos:h".to_string()],
    );
    assert_eq!(target, "nixos:h");
    assert_eq!(path, "packages.x.y");
}

// INVENTORY: nixd.1.6
#[test]
fn nixd_args_short_config() {
    let (target, path) = nixd_args(
        &["nixosConfigurations".to_string()],
        &["nixos:h".to_string()],
    );
    assert_eq!(target, "nixos:h");
    assert_eq!(path, "nixosConfigurations");
}

// INVENTORY: nixd.1.7
#[test]
fn nixd_args_short_modules() {
    let (target, path) = nixd_args(
        &[
            "modules".to_string(),
            "nixos".to_string(),
            "base".to_string(),
        ],
        &["nixos:h".to_string()],
    );
    assert_eq!(target, "nixos:h");
    assert_eq!(path, "modules.nixos.base");
}

// INVENTORY: nixd.1.8
#[test]
fn nixd_args_no_target() {
    let (target, path) = nixd_args(
        &["packages".to_string(), "x".to_string(), "y".to_string()],
        &[],
    );
    assert_eq!(target, "");
    assert_eq!(path, "packages.x.y");
}
