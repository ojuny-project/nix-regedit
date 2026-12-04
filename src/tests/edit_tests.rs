use super::*;
use crate::test_support::{env_lock, is_root, read, write_script, PathGuard, TempDir};

fn path_string(path: &Path) -> &str {
    path.to_str().unwrap()
}

// INVENTORY: write.3.1
#[test]
fn reverse_order() {
    let _lock = env_lock();
    let dir = TempDir::new("write-reverse");
    let file = dir.write("a.nix", "abcdef");
    let _path = PathGuard::only(dir.path());
    set_values_in_file(
        path_string(&file),
        &[(0, 1, "X".to_string()), (4, 5, "Y".to_string())],
    )
    .unwrap();
    assert_eq!(read(&file), "XbcdYf");
}

// INVENTORY: write.3.2
#[test]
fn reverse_keeps_offsets() {
    let _lock = env_lock();
    let dir = TempDir::new("write-offsets");
    let file = dir.write("a.nix", "0123456789");
    let _path = PathGuard::only(dir.path());
    set_values_in_file(
        path_string(&file),
        &[(0, 2, "AB".to_string()), (5, 7, "CD".to_string())],
    )
    .unwrap();
    assert_eq!(read(&file), "AB234CD789");
}

// INVENTORY: write.3.3
#[test]
fn span_start_after_end() {
    let _lock = env_lock();
    let dir = TempDir::new("write-span-start");
    let file = dir.write("a.nix", "abc");
    let _path = PathGuard::only(dir.path());
    let error = set_values_in_file(path_string(&file), &[(5, 2, String::new())]).unwrap_err();
    assert_eq!(
        error,
        format!("span 5..2 out of range for {}", path_string(&file))
    );
}

// INVENTORY: write.3.4
#[test]
fn span_end_past_eof() {
    let _lock = env_lock();
    let dir = TempDir::new("write-span-end");
    let file = dir.write("a.nix", "abc");
    let _path = PathGuard::only(dir.path());
    let error = set_values_in_file(path_string(&file), &[(0, 9999, String::new())]).unwrap_err();
    assert_eq!(
        error,
        format!("span 0..9999 out of range for {}", path_string(&file))
    );
}

// INVENTORY: write.3.5
#[test]
fn empty_edits_rewrite() {
    let _lock = env_lock();
    let dir = TempDir::new("write-empty");
    let file = dir.write("a.nix", "original");
    let bin = dir.mkdir("bin");
    write_script(
        &bin,
        "nixfmt",
        "#!/bin/sh\ncat >/dev/null\nprintf 'formatted\\n'\n",
    );
    let _path = PathGuard::prepend(&bin);
    set_values_in_file(path_string(&file), &[]).unwrap();
    assert_eq!(read(&file), "formatted\n");
}

// INVENTORY: write.3.6
#[test]
fn overlapping_allowed() {
    let _lock = env_lock();
    let dir = TempDir::new("write-overlap");
    let file = dir.write("a.nix", "abcdef");
    let _path = PathGuard::only(dir.path());
    set_values_in_file(
        path_string(&file),
        &[(0, 4, "XXXX".to_string()), (2, 6, "YYYY".to_string())],
    )
    .unwrap();
    assert_eq!(read(&file), "XXXXYY");
}

// INVENTORY: write.3.7
#[test]
fn cannot_read_file() {
    if is_root() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let _lock = env_lock();
    let dir = TempDir::new("write-unreadable");
    let file = dir.write("a.nix", "abc");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    let error = set_values_in_file(path_string(&file), &[]).unwrap_err();
    assert!(
        error.starts_with(&format!("cannot read {}: ", path_string(&file))),
        "{error}"
    );
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
}

// INVENTORY: write.4.1
#[test]
fn nixfmt_stdout_used() {
    let _lock = env_lock();
    let dir = TempDir::new("write-nixfmt-stdout");
    let file = dir.write("a.nix", "original");
    let bin = dir.mkdir("bin");
    write_script(
        &bin,
        "nixfmt",
        "#!/bin/sh\ncat >/dev/null\nprintf 'formatted\\n'\n",
    );
    let _path = PathGuard::prepend(&bin);
    set_values_in_file(path_string(&file), &[(0, 8, "edited".to_string())]).unwrap();
    assert_eq!(read(&file), "formatted\n");
}

// INVENTORY: write.4.2
#[test]
fn nixfmt_missing_fallback() {
    let _lock = env_lock();
    let dir = TempDir::new("write-nixfmt-missing");
    let file = dir.write("a.nix", "abc");
    let _path = PathGuard::only(dir.path());
    set_values_in_file(path_string(&file), &[(0, 1, "Z".to_string())]).unwrap();
    assert_eq!(read(&file), "Zbc");
}

// INVENTORY: write.4.3
#[test]
fn nixfmt_nonzero_fallback() {
    let _lock = env_lock();
    let dir = TempDir::new("write-nixfmt-fail");
    let file = dir.write("a.nix", "abc");
    let bin = dir.mkdir("bin");
    write_script(&bin, "nixfmt", "#!/bin/sh\ncat >/dev/null\nexit 1\n");
    let _path = PathGuard::prepend(&bin);
    set_values_in_file(path_string(&file), &[(0, 1, "Z".to_string())]).unwrap();
    assert_eq!(read(&file), "Zbc");
}

// INVENTORY: write.4.4
#[test]
fn nixfmt_invalid_utf8() {
    let _lock = env_lock();
    let dir = TempDir::new("write-nixfmt-utf8");
    let file = dir.write("a.nix", "abc");
    let bin = dir.mkdir("bin");
    write_script(
        &bin,
        "nixfmt",
        "#!/bin/sh\ncat >/dev/null\nprintf '\\377\\376'\n",
    );
    let _path = PathGuard::prepend(&bin);
    set_values_in_file(path_string(&file), &[(0, 1, "Z".to_string())]).unwrap();
    assert_eq!(read(&file), "Zbc");
}

// INVENTORY: write.4.5
#[test]
fn nixfmt_stderr_dropped() {
    let _lock = env_lock();
    let dir = TempDir::new("write-nixfmt-stderr");
    let file = dir.write("a.nix", "abc");
    let bin = dir.mkdir("bin");
    write_script(
        &bin,
        "nixfmt",
        "#!/bin/sh\ncat >/dev/null\nprintf 'stderr noise' >&2\nexit 0\n",
    );
    let _path = PathGuard::prepend(&bin);
    set_values_in_file(path_string(&file), &[(0, 1, "Z".to_string())]).unwrap();
    let contents = read(&file);
    assert!(!contents.contains("stderr noise"));
}

// INVENTORY: write.4.6
#[test]
fn fallback_reports_success() {
    let _lock = env_lock();
    let dir = TempDir::new("write-fallback-ok");
    let file = dir.write("a.nix", "abc");
    let _path = PathGuard::only(dir.path());
    assert!(set_values_in_file(path_string(&file), &[]).is_ok());
}

// INVENTORY: write.4.7
#[test]
fn nixfmt_reads_stdin() {
    let _lock = env_lock();
    let dir = TempDir::new("write-nixfmt-stdin");
    let file = dir.write("a.nix", "abc");
    let bin = dir.mkdir("bin");
    let captured = dir.file("captured");
    write_script(
        &bin,
        "nixfmt",
        &format!("#!/bin/sh\ncat > {}\nprintf 'x'\n", captured.display()),
    );
    let _path = PathGuard::prepend(&bin);
    set_values_in_file(path_string(&file), &[(0, 1, "Z".to_string())]).unwrap();
    assert_eq!(read(&captured), "Zbc");
}

// INVENTORY: write.5.1
#[test]
fn temp_path_name() {
    let _lock = env_lock();
    let dir = TempDir::new("write-temp-name");
    let file = dir.write("a.nix", "abc");
    let sentinel = dir.write("a.nix-regedit.tmp", "sentinel");
    let _path = PathGuard::only(dir.path());
    set_values_in_file(path_string(&file), &[(0, 1, "Z".to_string())]).unwrap();
    assert!(!sentinel.exists());
    assert_eq!(read(&file), "Zbc");
}

// INVENTORY: write.5.2
#[test]
fn cannot_write_tmp() {
    if is_root() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let _lock = env_lock();
    let dir = TempDir::new("write-readonly-tmp");
    let file = dir.write("a.nix", "abc");
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
    let error = set_values_in_file(path_string(&file), &[]).unwrap_err();
    assert!(error.starts_with("cannot write "), "{error}");
    assert!(error.contains("nix-regedit.tmp"), "{error}");
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
}

// INVENTORY: write.5.3
#[test]
fn rename_replaces() {
    let _lock = env_lock();
    let dir = TempDir::new("write-rename");
    let file = dir.write("a.nix", "abc");
    let _path = PathGuard::only(dir.path());
    set_values_in_file(path_string(&file), &[(0, 3, "new".to_string())]).unwrap();
    assert_eq!(read(&file), "new");
}

// INVENTORY: write.5.4
#[test]
fn cannot_replace() {
    let dir = TempDir::new("write-rename-fail");
    let target = dir.mkdir("target");
    let error = write_atomic(path_string(&target), "new").unwrap_err();
    assert!(
        error.starts_with(&format!("cannot replace {}: ", path_string(&target))),
        "{error}"
    );
}

// INVENTORY: write.5.5
#[test]
fn failure_keeps_original() {
    if is_root() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let _lock = env_lock();
    let dir = TempDir::new("write-keep-original");
    let file = dir.write("a.nix", "original");
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
    assert!(set_values_in_file(path_string(&file), &[]).is_err());
    assert_eq!(read(&file), "original");
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
}

// INVENTORY: write.5.6
#[test]
fn temp_in_same_dir() {
    let _lock = env_lock();
    let dir = TempDir::new("write-temp-dir");
    let file = dir.write("sub/a.nix", "abc");
    let sentinel = dir.write("sub/a.nix-regedit.tmp", "sentinel");
    let _path = PathGuard::only(dir.path());
    set_values_in_file(path_string(&file), &[(0, 1, "Z".to_string())]).unwrap();
    assert!(!sentinel.exists());
    assert_eq!(read(&file), "Zbc");
}

// INVENTORY: write.5.7
#[test]
fn mode_umask() {
    use std::os::unix::fs::PermissionsExt;
    let _lock = env_lock();
    let dir = TempDir::new("write-mode");
    let probe = dir.write("probe", "");
    let default_mode = std::fs::metadata(&probe).unwrap().permissions().mode() & 0o777;
    let file = dir.write("a.nix", "abc");
    let mut permissions = std::fs::metadata(&file).unwrap().permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&file, permissions).unwrap();
    let _path = PathGuard::only(dir.path());
    set_values_in_file(path_string(&file), &[(0, 1, "Z".to_string())]).unwrap();
    let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode & 0o111, 0);
    assert_eq!(mode, default_mode);
}

// INVENTORY: write.5.8
#[test]
fn read_only_no_truncate() {
    if is_root() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let _lock = env_lock();
    let dir = TempDir::new("write-readonly-no-truncate");
    let file = dir.write("a.nix", "original");
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
    assert!(set_values_in_file(path_string(&file), &[]).is_err());
    assert_eq!(read(&file).len(), "original".len());
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
}

// INVENTORY: write.5.9
#[test]
fn no_backup_left() {
    let _lock = env_lock();
    let dir = TempDir::new("write-clean");
    let file = dir.write("a.nix", "abc");
    let _path = PathGuard::only(dir.path());
    set_values_in_file(path_string(&file), &[(0, 1, "Z".to_string())]).unwrap();
    let mut names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, vec!["a.nix".to_string()]);
}

// INVENTORY: write.6.1
#[test]
fn editable_store_rejected() {
    assert!(!editable("/nix/store/x.nix", "/work/repos/f"));
}

// INVENTORY: write.6.2
#[test]
fn editable_inside() {
    assert!(editable("/work/repos/f/a.nix", "/work/repos/f"));
}

// INVENTORY: write.6.3
#[test]
fn editable_outside() {
    assert!(!editable("/work/other/a.nix", "/work/repos/f"));
}

// INVENTORY: write.6.4
#[test]
fn editable_sibling() {
    assert!(!editable("/work/repos/f-extra/a.nix", "/work/repos/f"));
}

// INVENTORY: write.6.5
#[test]
fn editable_store_root() {
    assert!(!editable("/nix/store/x.nix", "/"));
}

// INVENTORY: write.6.6
#[test]
fn editable_equal_root() {
    assert!(editable("/work/repos/f", "/work/repos/f"));
}

// INVENTORY: write.6.7
#[test]
fn editable_dotdot() {
    assert!(editable("/work/repos/f/../f/a.nix", "/work/repos/f"));
}

// INVENTORY: write.6.8
#[test]
fn editable_empty_root() {
    assert!(editable("/etc/x.nix", ""));
}
