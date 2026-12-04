use std::path::Path;
use std::process::Command;

use crate::test_support::TempDir;

fn copy_checkout(destination: &Path) {
    let source = env!("CARGO_MANIFEST_DIR");
    let status = Command::new("cp")
        .arg("-a")
        .arg(format!("{source}/."))
        .arg(destination)
        .status()
        .unwrap();
    assert!(status.success());
}

// INVENTORY: flake.1.8
#[test]
#[ignore = "builds the flake with nix"]
fn rust_compile_error_fails_default_build() {
    let dir = TempDir::new("flake-broken");
    copy_checkout(dir.path());
    let main = dir.file("src/main.rs");
    let mut text = std::fs::read_to_string(&main).unwrap();
    text.push_str("\nfn broken( {\n");
    std::fs::write(&main, text).unwrap();
    let output = Command::new("nix")
        .arg("build")
        .arg(format!("{}#default", dir.path().display()))
        .arg("-o")
        .arg(dir.file("result"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("error"), "{stderr}");
    assert!(!dir.file("result/bin/nix-regedit").exists());
}

// INVENTORY: flake.10.4
#[test]
#[ignore = "builds the flake with nix and runs desktop-file-validate"]
fn desktop_entry_passes_desktop_file_validate() {
    let dir = TempDir::new("flake-desktop");
    copy_checkout(dir.path());
    let output = Command::new("nix")
        .arg("build")
        .arg(format!("{}#default", dir.path().display()))
        .arg("-o")
        .arg(dir.file("result"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let desktop = dir.file("result/share/applications/nix-regedit.desktop");
    assert!(desktop.is_file());
    let validation = Command::new("desktop-file-validate")
        .arg(&desktop)
        .output()
        .unwrap();
    assert!(validation.status.success());
    assert!(validation.stdout.is_empty());
    assert!(validation.stderr.is_empty());
}
