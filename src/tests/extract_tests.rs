use std::collections::HashMap;
use std::path::Path;

use super::*;
use crate::test_support::{is_root, TempDir};

fn segment(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| part.to_string()).collect()
}

fn record(segments: &[&str], value: &str) -> Record {
    Record {
        segments: segment(segments),
        value: value.to_string(),
        ..Record::default()
    }
}

fn scan_file_only(text: &str) -> Vec<Record> {
    let mut out = Vec::new();
    let mut edges = Vec::new();
    let mut targets = Vec::new();
    scan_file(
        Path::new("test.nix"),
        text,
        &mut out,
        &mut edges,
        &mut targets,
    );
    out
}

fn scan_file_full(text: &str) -> (Vec<Record>, Vec<(Vec<String>, Vec<String>)>, Vec<String>) {
    let mut out = Vec::new();
    let mut edges = Vec::new();
    let mut targets = Vec::new();
    scan_file(
        Path::new("test.nix"),
        text,
        &mut out,
        &mut edges,
        &mut targets,
    );
    (out, edges, targets)
}

fn paths(records: &[Record]) -> Vec<String> {
    records
        .iter()
        .map(|record| record.segments.join("."))
        .collect()
}

fn parse_expr(text: &str) -> Expr {
    let root = rnix::Root::parse(text)
        .ok()
        .ok()
        .expect("fixture must parse");
    root.expr().expect("fixture must hold an expression")
}

fn repo(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new("scan");
    for (path, contents) in files {
        dir.write(path, contents);
    }
    dir
}

fn scan_temp(dir: &TempDir) -> Result<(Vec<Record>, Vec<String>), String> {
    scan_temp_path(dir.path())
}

fn scan_temp_path(path: &Path) -> Result<(Vec<Record>, Vec<String>), String> {
    scan_repo(&path.display().to_string())
}

// INVENTORY: scan.4.1
// INVENTORY: scan.4.7
// INVENTORY: scan.4.8
// INVENTORY: scan.5.1
// INVENTORY: scan.6.1
#[test]
fn scan_wrapped_module() {
    let text = r#"{ self, inputs, ... }: {
  flake.modules.nixos.audio = { config, pkgs, ... }: {
    services.pipewire = {
      enable = true;
      alsa.enable = true;
    };
    environment.systemPackages = with pkgs; [ pipewire ];
  };
}"#;
    let mut out = Vec::new();
    let mut edges = Vec::new();
    let mut targets = Vec::new();
    scan_file(
        Path::new("test.nix"),
        text,
        &mut out,
        &mut edges,
        &mut targets,
    );
    assert_eq!(out.len(), 3);
    assert_eq!(
        out.iter().map(|r| r.segments.join(".")).collect::<Vec<_>>(),
        vec![
            "modules.nixos.audio.services.pipewire.enable",
            "modules.nixos.audio.services.pipewire.alsa.enable",
            "modules.nixos.audio.environment.systemPackages"
        ]
    );
    assert_eq!(out[0].value, "true");
    assert_eq!(out[2].value, "[ pipewire ]");
}

// INVENTORY: scan.8.5
// INVENTORY: graph.1.1
// INVENTORY: graph.1.2
// INVENTORY: graph.4.2
// INVENTORY: graph.4.3
// INVENTORY: graph.4.4
#[test]
fn resolves_host_imports() {
    let text = r#"{ self, ... }: {
  flake.nixosConfigurations.host = lib.nixosSystem {
    modules = [ self.modules.nixos.base ];
  };
  flake.modules.nixos.base = { ... }: {
    imports = [ self.modules.nixos.extra ];
    services.base.enable = true;
  };
  flake.modules.nixos.extra = { ... }: {
    services.extra.enable = true;
  };
}"#;
    let mut raw = Vec::new();
    let mut edges = Vec::new();
    let mut targets = Vec::new();
    scan_file(
        Path::new("test.nix"),
        text,
        &mut raw,
        &mut edges,
        &mut targets,
    );
    assert_eq!(targets, vec!["nixos:host".to_string()]);
    let out = resolve(raw, edges);
    let merged: Vec<(String, String)> = out
        .iter()
        .filter(|r| !r.origin.is_empty())
        .map(|r| (r.segments.join("."), r.origin.clone()))
        .collect();
    assert!(merged.contains(&(
        "nixosConfigurations.host.services.base.enable".to_string(),
        "modules.nixos.base".to_string()
    )));
    assert!(merged.contains(&(
        "nixosConfigurations.host.services.extra.enable".to_string(),
        "modules.nixos.extra".to_string()
    )));
    assert!(merged.contains(&(
        "modules.nixos.base.services.extra.enable".to_string(),
        "modules.nixos.extra".to_string()
    )));
}

// INVENTORY: graph.2.1
// INVENTORY: graph.2.2
#[test]
fn resolves_with_scoped_imports() {
    let text = r#"{ self, ... }: {
  flake.nixosConfigurations.host = lib.nixosSystem {
    modules = [ self.modules.nixos.base ];
  };
  flake.modules.nixos.base = { ... }: {
    imports = with self.modules.nixos; [ common extra ];
    services.base.enable = true;
  };
  flake.modules.nixos.common = { ... }: {
    environment.systemPackages = [ pkgs.wget ];
  };
  flake.modules.nixos.extra = { ... }: {
    services.extra.enable = true;
  };
}"#;
    let mut raw = Vec::new();
    let mut edges = Vec::new();
    let mut targets = Vec::new();
    scan_file(
        Path::new("test.nix"),
        text,
        &mut raw,
        &mut edges,
        &mut targets,
    );
    let out = resolve(raw, edges);
    let merged: Vec<(String, String)> = out
        .iter()
        .filter(|r| !r.origin.is_empty())
        .map(|r| (r.segments.join("."), r.origin.clone()))
        .collect();
    assert!(merged.contains(&(
        "nixosConfigurations.host.environment.systemPackages".to_string(),
        "modules.nixos.common".to_string()
    )));
    assert!(merged.contains(&(
        "nixosConfigurations.host.services.extra.enable".to_string(),
        "modules.nixos.extra".to_string()
    )));
}

// INVENTORY: scan.7.9
// INVENTORY: scan.9.1
#[test]
fn records_value_refs() {
    let text = r#"{ self, ... }: {
  flake.modules.nixos.zen = { pkgs, ... }: {
    environment.systemPackages = [ self.packages.${pkgs.system}.zen-browser ];
  };
}"#;
    let mut out = Vec::new();
    let mut edges = Vec::new();
    let mut targets = Vec::new();
    scan_file(
        Path::new("test.nix"),
        text,
        &mut out,
        &mut edges,
        &mut targets,
    );
    assert_eq!(out.len(), 1);
    assert_eq!(
        out[0].refs,
        vec!["self.packages.${pkgs.system}.zen-browser".to_string()]
    );
}

// INVENTORY: scan.1.1
#[test]
fn cannot_read_dir() {
    if is_root() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("scan-unreadable");
    let blocked = dir.mkdir("blocked");
    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let error = scan_temp(&dir).unwrap_err();
    assert!(error.starts_with("cannot read "), "{error}");
    assert!(error.contains("blocked"), "{error}");
    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn scan_cannot_read_file() {
    if is_root() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let dir = repo(&[("a.nix", "{ flake.modules.nixos.m = { a.b = 1; }; }")]);
    let blocked = dir.file("a.nix");
    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let error = scan_temp(&dir).unwrap_err();
    assert!(error.starts_with("cannot read "), "{error}");
    assert!(error.contains("a.nix"), "{error}");
    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o644)).unwrap();
}

#[test]
fn scan_error_no_partial() {
    if is_root() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let dir = repo(&[
        ("a-readable.nix", "{ flake.modules.nixos.m = { a.b = 1; }; }"),
        (
            "z-unreadable.nix",
            "{ flake.modules.nixos.m = { c.d = 2; }; }",
        ),
    ]);
    assert!(!scan_file_only("{ flake.modules.nixos.m = { a.b = 1; }; }").is_empty());
    let blocked = dir.file("z-unreadable.nix");
    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let result = scan_temp(&dir);
    assert!(result.is_err());
    let error = result.unwrap_err();
    assert!(error.contains("z-unreadable.nix"), "{error}");
    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o644)).unwrap();
}

// INVENTORY: scan.1.2
#[test]
fn skips_flake_nix() {
    let dir = repo(&[("flake.nix", "{ flake.modules.nixos.m = { a.b = 1; }; }")]);
    let (records, _) = scan_temp(&dir).unwrap();
    assert!(records.is_empty(), "{:?}", paths(&records));
}

// INVENTORY: scan.1.3
#[test]
fn skips_underscore_file() {
    let dir = repo(&[("_private.nix", "{ flake.modules.nixos.m = { a.b = 1; }; }")]);
    let (records, _) = scan_temp(&dir).unwrap();
    assert!(records.is_empty());
}

// INVENTORY: scan.1.4
#[test]
fn skips_hidden_dir() {
    let dir = repo(&[(
        ".hidden/opts.nix",
        "{ flake.modules.nixos.m = { a.b = 1; }; }",
    )]);
    let (records, _) = scan_temp(&dir).unwrap();
    assert!(records.is_empty());
}

// INVENTORY: scan.1.5
#[test]
fn skips_result_dir() {
    let dir = repo(&[(
        "result/opts.nix",
        "{ flake.modules.nixos.m = { a.b = 1; }; }",
    )]);
    let (records, _) = scan_temp(&dir).unwrap();
    assert!(records.is_empty());
}

// INVENTORY: scan.1.6
#[test]
fn skips_target_dir() {
    let dir = repo(&[(
        "target/opts.nix",
        "{ flake.modules.nixos.m = { a.b = 1; }; }",
    )]);
    let (records, _) = scan_temp(&dir).unwrap();
    assert!(records.is_empty());
}

// INVENTORY: scan.1.7
#[test]
fn skips_non_nix() {
    let dir = repo(&[("notes.txt", "a.b = 1;")]);
    let (records, _) = scan_temp(&dir).unwrap();
    assert!(records.is_empty());
}

// INVENTORY: scan.1.8
#[test]
fn recurses_nix_files() {
    let dir = repo(&[(
        "a/b/c/opts.nix",
        "{ flake.modules.nixos.m = { services.x.enable = true; }; }",
    )]);
    let (records, _) = scan_temp(&dir).unwrap();
    assert_eq!(paths(&records), vec!["modules.nixos.m.services.x.enable"]);
}

// INVENTORY: scan.1.9
#[test]
fn keeps_dot_nix_file() {
    let dir = repo(&[(".opts.nix", "{ flake.modules.nixos.m = { a.b = 1; }; }")]);
    let (records, _) = scan_temp(&dir).unwrap();
    assert_eq!(paths(&records), vec!["modules.nixos.m.a.b"]);
}

// INVENTORY: scan.1.10
#[test]
fn skips_underscore_dir() {
    let dir = repo(&[
        (
            "_private/opts.nix",
            "{ flake.modules.nixos.m = { a.b = 1; }; }",
        ),
        ("ok/opts.nix", "{ flake.modules.nixos.m = { a.b = 1; }; }"),
    ]);
    let (records, _) = scan_temp(&dir).unwrap();
    assert_eq!(paths(&records), vec!["modules.nixos.m.a.b"]);
}

// INVENTORY: scan.2.1
#[test]
fn parse_error_no_records() {
    let records = scan_file_only("{ a = ; }");
    assert!(records.is_empty());
}

// INVENTORY: scan.2.2
#[test]
fn parse_error_continues() {
    let dir = repo(&[
        ("a-broken.nix", "{ a = ; }"),
        ("b-good.nix", "{ flake.modules.nixos.m = { a.b = 1; }; }"),
    ]);
    let (records, _) = scan_temp(&dir).unwrap();
    assert!(paths(&records).contains(&"modules.nixos.m.a.b".to_string()));
}

// INVENTORY: scan.2.3
#[test]
fn parse_error_ok() {
    let dir = repo(&[
        ("a-broken.nix", "{ a = ; }"),
        ("b-good.nix", "{ flake.modules.nixos.m = { a.b = 1; }; }"),
    ]);
    let result = scan_temp(&dir);
    assert!(result.is_ok());
    assert!(paths(&result.unwrap().0).contains(&"modules.nixos.m.a.b".to_string()));
}

// INVENTORY: scan.3.1
#[test]
fn two_components_ignored() {
    assert!(scan_file_only("{ flake.a = 1; }").is_empty());
}

// INVENTORY: scan.3.2
#[test]
fn three_components_recorded() {
    let records = scan_file_only("{ flake.a.b = 1; }");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].segments, segment(&["a", "b"]));
}

// INVENTORY: scan.3.3
#[test]
fn non_flake_output_ignored() {
    assert!(scan_file_only("other.a.b = 1;").is_empty());
}

// INVENTORY: scan.3.4
#[test]
fn bare_flake_ignored() {
    assert!(scan_file_only("flake = 1;").is_empty());
}

// INVENTORY: scan.3.5
#[test]
fn module_body_scalar() {
    assert!(scan_file_only("{ flake.modules.foo = 1; }").is_empty());
}

// INVENTORY: scan.3.6
#[test]
fn no_attr_path_ignored() {
    assert!(scan_file_only("{ inherit (x) y; }").is_empty());
}

// INVENTORY: scan.4.2
#[test]
fn unwraps_let_body() {
    let records = scan_file_only("{ flake.modules.nixos.m = let v = 1; in { a.b = 2; }; }");
    assert_eq!(paths(&records), vec!["modules.nixos.m.a.b"]);
}

// INVENTORY: scan.4.3
#[test]
fn unwraps_with_body() {
    let records = scan_file_only("{ flake.modules.nixos.m = with lib; { a.b = 3; }; }");
    assert_eq!(paths(&records), vec!["modules.nixos.m.a.b"]);
}

// INVENTORY: scan.4.4
#[test]
fn unwraps_paren_body() {
    let records = scan_file_only("{ flake.modules.nixos.m = ({ a.b = 4; }); }");
    assert_eq!(paths(&records), vec!["modules.nixos.m.a.b"]);
}

// INVENTORY: scan.4.5
#[test]
fn unwraps_nested_wrappers() {
    let records =
        scan_file_only("{ flake.modules.nixos.m = x: with y; (let z = 1; in { a.b = 5; }); }");
    assert_eq!(paths(&records), vec!["modules.nixos.m.a.b"]);
}

// INVENTORY: scan.4.6
#[test]
fn non_attrset_body() {
    assert!(scan_file_only("{ flake.modules.nixos.m = 42; }").is_empty());
}

// INVENTORY: scan.5.2
#[test]
fn imports_skipped() {
    let records = scan_file_only("{ flake.modules.nixos.m = { imports = [ ./x.nix ]; }; }");
    assert!(records.iter().all(|record| record.segments[0] != "imports"));
    assert!(records.is_empty());
}

// INVENTORY: scan.5.3
#[test]
fn nested_imports_kept() {
    let records = scan_file_only("{ flake.modules.nixos.m = { foo.imports = 1; }; }");
    assert_eq!(paths(&records), vec!["modules.nixos.m.foo.imports"]);
}

// INVENTORY: scan.5.4
#[test]
fn dynamic_component_skipped() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a.${x}.b = 1; }; }");
    assert!(records.is_empty());
}

// INVENTORY: scan.5.5
#[test]
fn empty_component_kept() {
    let records = scan_file_only("{ flake.modules.nixos.m = { \"\" = 1; }; }");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].segments, segment(&["modules", "nixos", "m", ""]));
    assert_eq!(records[0].value, "1");
}

// INVENTORY: scan.5.6
#[test]
fn leaf_full_path() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a.b = \"v\"; }; }");
    assert_eq!(paths(&records), vec!["modules.nixos.m.a.b"]);
    assert_eq!(records[0].value, "\"v\"");
}

// INVENTORY: scan.5.7
#[test]
fn attrset_paren_descent() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a = ({ b = 1; }); }; }");
    assert_eq!(paths(&records), vec!["modules.nixos.m.a.b"]);
}

// INVENTORY: scan.5.8
#[test]
fn source_order() {
    let records = scan_file_only("{ flake.modules.nixos.m = { z = 1; a = 2; }; }");
    assert_eq!(
        paths(&records),
        vec!["modules.nixos.m.z", "modules.nixos.m.a"]
    );
}

// INVENTORY: scan.5.9
#[test]
fn mkmerge_not_descended() {
    let records =
        scan_file_only("{ flake.modules.nixos.m = { config = lib.mkMerge [ { a.b = 1; } ]; }; }");
    assert_eq!(paths(&records), vec!["modules.nixos.m.config"]);
    assert_eq!(records[0].value, "lib.mkMerge [ { a.b = 1; } ]");
}

// INVENTORY: scan.6.2
#[test]
fn value_let_body() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a = let v = 1; in v; }; }");
    assert_eq!(records[0].value, "v");
}

// INVENTORY: scan.6.3
#[test]
fn value_paren() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a = (1 + 2); }; }");
    assert_eq!(records[0].value, "1 + 2");
}

// INVENTORY: scan.6.4
#[test]
fn value_nested() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a = ((with p; (1))); }; }");
    assert_eq!(records[0].value, "1");
}

// INVENTORY: scan.6.5
#[test]
fn span_inner_value() {
    let text = "{ flake.modules.nixos.m = { a = (42); }; }";
    let records = scan_file_only(text);
    assert_eq!(&text[records[0].byte_start..records[0].byte_end], "42");
}

// INVENTORY: scan.6.6
#[test]
fn value_multiline() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a = [\n  1\n  2\n]; }; }");
    assert!(records[0].value.contains('\n'));
    assert_eq!(records[0].value.matches('\n').count(), 3);
}

// INVENTORY: scan.6.7
#[test]
fn let_bindings_not_options() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a = let b = 1; in b; }; }");
    assert!(records
        .iter()
        .all(|record| record.segments.last().unwrap() != "b"));
}

// INVENTORY: scan.7.1
#[test]
fn span_exact() {
    let text = "{ flake.modules.nixos.m = { a = 123; }; }";
    let records = scan_file_only(text);
    assert_eq!(&text[records[0].byte_start..records[0].byte_end], "123");
}

// INVENTORY: scan.7.2
#[test]
fn line_is_one_based() {
    let records = scan_file_only("{\n\n  flake.modules.nixos.m = { a = 1; };\n}\n");
    assert_eq!(records[0].line, 3);
}

// INVENTORY: scan.7.3
#[test]
fn col_is_one_based() {
    let records = scan_file_only("{ flake.modules.nixos.m = {\na = 1;\n}; }");
    assert_eq!(records[0].line, 2);
    assert_eq!(records[0].col, 5);
}

// INVENTORY: scan.7.4
#[test]
fn first_line() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a = 1; }; }");
    assert_eq!(records[0].line, 1);
}

// INVENTORY: scan.7.5
#[test]
fn multibyte_col() {
    let plain = scan_file_only("{ flake.modules.nixos.m = {\na.\"x\" = 1;\n}; }");
    let multibyte = scan_file_only("{ flake.modules.nixos.m = {\na.\"ä\" = 1;\n}; }");
    assert_eq!(plain[0].col, 9);
    assert_eq!(multibyte[0].col, 9);
}

// INVENTORY: scan.7.6
#[test]
fn carriage_return_col() {
    let plain = scan_file_only("{ flake.modules.nixos.m = { a = 1; }; }");
    let carriage = scan_file_only("{ flake.modules.nixos.m = { a =\r 1; }; }");
    assert_eq!(plain[0].line, 1);
    assert_eq!(carriage[0].line, 1);
    assert_eq!(carriage[0].col, plain[0].col + 1);
}

// INVENTORY: scan.7.7
#[test]
fn refs_sorted_dedup() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a = [ self.a self.b self.a ]; }; }");
    assert_eq!(records[0].refs, vec!["self.a", "self.b"]);
}

// INVENTORY: scan.7.8
#[test]
fn bare_self_no_ref() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a = self; }; }");
    assert!(records[0].refs.is_empty());
}

// INVENTORY: scan.8.1
#[test]
fn nixos_config_whole() {
    let records = scan_file_only("{ flake.nixosConfigurations.host = { }; }");
    assert_eq!(records.len(), 1);
    assert_eq!(
        records[0].segments,
        segment(&["nixosConfigurations", "host"])
    );
}

// INVENTORY: scan.8.2
#[test]
fn home_config_whole() {
    let records = scan_file_only("{ flake.homeConfigurations.user = { }; }");
    assert_eq!(
        records[0].segments,
        segment(&["homeConfigurations", "user"])
    );
}

// INVENTORY: scan.8.3
#[test]
fn darwin_config_whole() {
    let records = scan_file_only("{ flake.darwinConfigurations.host = { }; }");
    assert_eq!(
        records[0].segments,
        segment(&["darwinConfigurations", "host"])
    );
}

// INVENTORY: scan.8.4
#[test]
fn packages_components() {
    let records = scan_file_only("{ flake.packages.x86_64-linux.foo = 1; }");
    assert_eq!(
        records[0].segments,
        segment(&["packages", "x86_64-linux", "foo"])
    );
}

// INVENTORY: scan.8.6
#[test]
fn home_target() {
    let (_, _, targets) = scan_file_full("{ flake.homeConfigurations.user = { }; }");
    assert_eq!(targets, vec!["home:user".to_string()]);
}

// INVENTORY: scan.8.7
#[test]
fn darwin_target() {
    let (_, _, targets) = scan_file_full("{ flake.darwinConfigurations.host = { }; }");
    assert_eq!(targets, vec!["darwin:host".to_string()]);
}

// INVENTORY: scan.8.8
#[test]
fn targets_sorted_dedup() {
    let dir = repo(&[(
        "a.nix",
        "{ flake.nixosConfigurations.z = { }; flake.nixosConfigurations.a = { }; flake.nixosConfigurations.a = { }; }",
    )]);
    let (_, targets) = scan_temp(&dir).unwrap();
    assert_eq!(targets, vec!["nixos:a".to_string(), "nixos:z".to_string()]);
}

// INVENTORY: scan.8.9
#[test]
fn packages_no_target() {
    let (_, _, targets) = scan_file_full("{ flake.packages.x86_64-linux.foo = 1; }");
    assert!(targets.is_empty());
}

// INVENTORY: scan.9.2
#[test]
fn nested_refs() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a = [ (f self.x) (g self.y) ]; }; }");
    assert_eq!(records[0].refs, vec!["self.x", "self.y"]);
}

// INVENTORY: scan.9.3
#[test]
fn non_self_chain() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a = other.x.y; }; }");
    assert!(records[0].refs.is_empty());
}

// INVENTORY: scan.9.4
#[test]
fn paren_self_chain() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a = (self.x.y); }; }");
    assert_eq!(records[0].refs, vec!["self.x.y"]);
}

// INVENTORY: scan.9.5
#[test]
fn attrset_refs() {
    let mut refs = Vec::new();
    collect_value_refs(&parse_expr("{ x = self.p; y = self.q; }"), &mut refs);
    assert!(refs.is_empty());
}

// INVENTORY: scan.10.1
#[test]
fn dynamic_module_prefix() {
    let records = scan_file_only("{ flake.modules.nixos.${kind} = { enable = true; }; }");
    assert_eq!(paths(&records), vec!["modules.nixos.enable"]);
}

// INVENTORY: scan.10.2
#[test]
fn dynamic_package_dropped() {
    let records = scan_file_only("{ flake.packages.${sys}.foo = 1; }");
    assert_eq!(paths(&records), vec!["packages.foo"]);
}

// INVENTORY: scan.10.3
#[test]
fn dynamic_collapse_skipped() {
    assert!(scan_file_only("{ flake.${x}.y = 1; }").is_empty());
}

// INVENTORY: scan.10.4
#[test]
fn quoted_component() {
    let records = scan_file_only("{ flake.\"quoted\".x = 1; }");
    assert_eq!(records[0].segments[0], "quoted");
}

// INVENTORY: scan.10.5
#[test]
fn dynamic_then_static() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a.${x}.b = 1; c.d = 2; }; }");
    assert_eq!(paths(&records), vec!["modules.nixos.m.c.d"]);
}

// INVENTORY: scan.10.6
#[test]
fn static_beside_dynamic() {
    let records = scan_file_only("{ flake.modules.nixos.m = { a = { ${x} = 1; b = 2; }; }; }");
    assert_eq!(paths(&records), vec!["modules.nixos.m.a.b"]);
}

// INVENTORY: graph.1.3
#[test]
fn shared_modules_edge() {
    let (_, edges, _) = scan_file_full(
        "{ flake.modules.nixos.m = { home-manager.sharedModules = [ self.modules.home.x ]; }; }",
    );
    assert!(edges.contains(&(
        segment(&["modules", "nixos", "m"]),
        segment(&["modules", "home", "x"])
    )));
}

// INVENTORY: graph.1.4
#[test]
fn nested_imports_edge() {
    let (_, edges, _) =
        scan_file_full("{ flake.modules.nixos.m = { config = { imports = [ self.m ]; }; }; }");
    assert!(edges.contains(&(segment(&["modules", "nixos", "m"]), segment(&["m"]))));
}

// INVENTORY: graph.1.5
#[test]
fn non_list_imports() {
    let (_, edges, _) = scan_file_full("{ flake.modules.nixos.m = { imports = 42; }; }");
    assert!(edges.is_empty());
}

// INVENTORY: graph.1.6
#[test]
fn foo_modules_not_edge() {
    let (_, edges, _) =
        scan_file_full("{ flake.modules.nixos.m = { foo.modules = [ self.x ]; }; }");
    assert!(edges.is_empty());
}

// INVENTORY: graph.1.7
#[test]
fn two_edges() {
    let (_, edges, _) =
        scan_file_full("{ flake.modules.nixos.m = { imports = [ self.a self.b ]; }; }");
    assert!(edges.contains(&(segment(&["modules", "nixos", "m"]), segment(&["a"]))));
    assert!(edges.contains(&(segment(&["modules", "nixos", "m"]), segment(&["b"]))));
}

// INVENTORY: graph.2.3
#[test]
fn nested_with_scopes() {
    let (_, edges, _) = scan_file_full(
        "{ flake.modules.nixos.m = { imports = with self.outer; with self.inner; [ common ]; }; }",
    );
    assert!(edges.contains(&(
        segment(&["modules", "nixos", "m"]),
        segment(&["outer", "common"])
    )));
    assert!(edges.contains(&(
        segment(&["modules", "nixos", "m"]),
        segment(&["inner", "common"])
    )));
}

// INVENTORY: graph.2.4
#[test]
fn non_static_with() {
    let (_, edges, _) =
        scan_file_full("{ flake.modules.nixos.m = { imports = with (f x); [ a ]; }; }");
    assert!(edges.is_empty());
}

// INVENTORY: graph.2.5
#[test]
fn with_let_list() {
    let (_, edges, _) = scan_file_full(
        "{ flake.modules.nixos.m = { imports = with self.modules.nixos; let v = 1; in [ common ]; }; }",
    );
    assert!(edges.contains(&(
        segment(&["modules", "nixos", "m"]),
        segment(&["modules", "nixos", "common"])
    )));
}

// INVENTORY: graph.2.6
#[test]
fn with_paren_list() {
    let (_, edges, _) = scan_file_full(
        "{ flake.modules.nixos.m = { imports = with self.modules.nixos; ([ common ]); }; }",
    );
    assert!(edges.contains(&(
        segment(&["modules", "nixos", "m"]),
        segment(&["modules", "nixos", "common"])
    )));
}

// INVENTORY: graph.2.7
#[test]
fn with_concat_list() {
    let (_, edges, _) = scan_file_full(
        "{ flake.modules.nixos.m = { imports = with self.modules.nixos; [ common ] ++ [ extra ]; }; }",
    );
    assert!(edges.contains(&(
        segment(&["modules", "nixos", "m"]),
        segment(&["modules", "nixos", "common"])
    )));
    assert!(edges.contains(&(
        segment(&["modules", "nixos", "m"]),
        segment(&["modules", "nixos", "extra"])
    )));
}

// INVENTORY: graph.2.8
#[test]
fn bare_without_scope() {
    let (_, edges, _) = scan_file_full("{ flake.modules.nixos.m = { imports = [ common ]; }; }");
    assert!(edges.is_empty());
}

// INVENTORY: graph.2.9
#[test]
fn self_path_inside_with() {
    let (_, edges, _) = scan_file_full(
        "{ flake.modules.nixos.m = { imports = with self.modules.nixos; [ self.modules.other.x ]; }; }",
    );
    assert!(edges.contains(&(
        segment(&["modules", "nixos", "m"]),
        segment(&["modules", "other", "x"])
    )));
}

// INVENTORY: graph.3.1
#[test]
fn static_self_path_simple() {
    assert_eq!(
        static_self_path(&parse_expr("self.a.b")),
        Some(segment(&["a", "b"]))
    );
}

// INVENTORY: graph.3.2
#[test]
fn static_self_path_dynamic() {
    assert_eq!(static_self_path(&parse_expr("self.${x}.y")), None);
}

// INVENTORY: graph.3.3
#[test]
fn static_self_path_bare() {
    assert_eq!(static_self_path(&parse_expr("self")), None);
}

// INVENTORY: graph.3.4
#[test]
fn static_self_path_quoted() {
    assert_eq!(
        static_self_path(&parse_expr("self.\"a\".b")),
        Some(segment(&["a", "b"]))
    );
}

// INVENTORY: graph.3.5
#[test]
fn static_self_path_paren() {
    assert_eq!(
        static_self_path(&parse_expr("(self.a.b)")),
        Some(segment(&["a", "b"]))
    );
}

// INVENTORY: graph.3.6
#[test]
fn static_self_path_other() {
    assert_eq!(static_self_path(&parse_expr("other.a.b")), None);
}

// INVENTORY: graph.4.1
#[test]
fn merge_keeps_originals() {
    let raw = vec![
        record(&["first"], "1"),
        record(
            &["modules", "nixos", "base", "services", "x", "enable"],
            "true",
        ),
    ];
    let out = resolve(
        raw,
        vec![(segment(&["host"]), segment(&["modules", "nixos", "base"]))],
    );
    assert!(paths(&out).contains(&"first".to_string()));
    assert!(paths(&out).contains(&"modules.nixos.base.services.x.enable".to_string()));
}

// INVENTORY: graph.4.5
#[test]
fn short_record_not_merged() {
    let raw = vec![record(&["modules", "nixos"], "1")];
    let out = resolve(
        raw,
        vec![(segment(&["host"]), segment(&["modules", "nixos", "base"]))],
    );
    assert!(out.iter().all(|record| record.origin.is_empty()));
}

// INVENTORY: graph.4.6
#[test]
fn empty_target_skipped() {
    let raw = vec![record(&["a"], "1")];
    let out = resolve(
        raw,
        vec![(
            segment(&["host"]),
            segment(&["modules", "nixos", "missing"]),
        )],
    );
    assert!(out.iter().all(|record| record.origin.is_empty()));
}

// INVENTORY: graph.4.7
#[test]
fn importer_sorted() {
    let raw = vec![record(&["x"], "1")];
    let out = resolve(
        raw,
        vec![
            (segment(&["z"]), segment(&["x"])),
            (segment(&["a"]), segment(&["x"])),
        ],
    );
    let merged: Vec<String> = out
        .iter()
        .filter(|record| !record.origin.is_empty())
        .map(|record| record.segments.join("."))
        .collect();
    assert_eq!(merged, vec!["a".to_string(), "z".to_string()]);
}

// INVENTORY: graph.4.8
#[test]
fn two_hop_merge() {
    let raw = vec![
        record(&["a"], "1"),
        record(&["b"], "2"),
        record(&["c"], "3"),
    ];
    let out = resolve(
        raw,
        vec![
            (segment(&["a"]), segment(&["b"])),
            (segment(&["b"]), segment(&["c"])),
        ],
    );
    let merged: Vec<String> = out
        .iter()
        .filter(|record| record.segments == segment(&["a"]) && !record.origin.is_empty())
        .map(|record| record.origin.clone())
        .collect();
    assert!(merged.contains(&"b".to_string()));
    assert!(merged.contains(&"c".to_string()));
    assert_eq!(merged.len(), 2);
}

// INVENTORY: graph.4.9
#[test]
fn original_origin_empty() {
    let raw = vec![record(&["modules", "nixos", "base", "x"], "1")];
    let out = resolve(
        raw,
        vec![(segment(&["host"]), segment(&["modules", "nixos", "base"]))],
    );
    let original = out
        .iter()
        .find(|record| record.segments == segment(&["modules", "nixos", "base", "x"]))
        .unwrap();
    assert!(original.origin.is_empty());
}

// INVENTORY: graph.5.1
#[test]
fn entity_key_module() {
    assert_eq!(
        entity_key(&segment(&["modules", "nixos", "base", "services", "x"])),
        segment(&["modules", "nixos", "base"])
    );
}

// INVENTORY: graph.5.2
#[test]
fn entity_key_short() {
    assert_eq!(
        entity_key(&segment(&["modules", "nixos"])),
        segment(&["modules", "nixos"])
    );
}

// INVENTORY: graph.5.3
#[test]
fn entity_key_non_module() {
    assert_eq!(
        entity_key(&segment(&["packages", "x86_64-linux", "foo"])),
        segment(&["packages", "x86_64-linux", "foo"])
    );
}

// INVENTORY: graph.5.4
#[test]
fn one_entity_key() {
    let mut adjacency: HashMap<Vec<String>, Vec<String>> = HashMap::new();
    for path in [
        segment(&["modules", "nixos", "base", "a"]),
        segment(&["modules", "nixos", "base", "b"]),
    ] {
        adjacency
            .entry(entity_key(&path))
            .or_default()
            .push(path.join("."));
    }
    assert_eq!(adjacency.len(), 1);
    assert!(adjacency.contains_key(&segment(&["modules", "nixos", "base"])));
}

// INVENTORY: graph.5.5
#[test]
fn import_all_body_records() {
    let raw = vec![
        record(&["modules", "nixos", "base", "a"], "1"),
        record(&["modules", "nixos", "base", "b"], "2"),
        record(&["modules", "nixos", "base", "c"], "3"),
    ];
    let out = resolve(
        raw,
        vec![(segment(&["host"]), segment(&["modules", "nixos", "base"]))],
    );
    let merged: Vec<String> = out
        .iter()
        .filter(|record| record.origin == "modules.nixos.base")
        .map(|record| record.segments.join("."))
        .collect();
    assert_eq!(
        merged,
        vec![
            "host.a".to_string(),
            "host.b".to_string(),
            "host.c".to_string()
        ]
    );
}

fn adjacency(edges: &[(&[&str], &[&str])]) -> HashMap<Vec<String>, Vec<Vec<String>>> {
    let mut map: HashMap<Vec<String>, Vec<Vec<String>>> = HashMap::new();
    for (from, to) in edges {
        map.entry(segment(from)).or_default().push(segment(to));
    }
    map
}

// INVENTORY: graph.6.1
#[test]
fn reach_direct() {
    let map = adjacency(&[(&["start"], &["a"])]);
    assert_eq!(reachable(&segment(&["start"]), &map), vec![segment(&["a"])]);
}

// INVENTORY: graph.6.2
#[test]
fn reach_second_hop() {
    let map = adjacency(&[(&["start"], &["a"]), (&["a"], &["b"])]);
    let found = reachable(&segment(&["start"]), &map);
    assert!(found.contains(&segment(&["a"])));
    assert!(found.contains(&segment(&["b"])));
}

// INVENTORY: graph.6.3
#[test]
fn reach_no_start() {
    let map = adjacency(&[(&["start"], &["a"]), (&["a"], &["start"])]);
    let found = reachable(&segment(&["start"]), &map);
    assert_eq!(found, vec![segment(&["a"])]);
}

// INVENTORY: graph.6.4
#[test]
fn reach_cycle() {
    let map = adjacency(&[(&["a"], &["b"]), (&["b"], &["c"]), (&["c"], &["b"])]);
    let found = reachable(&segment(&["a"]), &map);
    assert_eq!(
        found
            .iter()
            .filter(|entry| **entry == segment(&["b"]))
            .count(),
        1
    );
    assert_eq!(
        found
            .iter()
            .filter(|entry| **entry == segment(&["c"]))
            .count(),
        1
    );
}

// INVENTORY: graph.6.5
#[test]
fn reach_duplicate() {
    let map = adjacency(&[(&["a"], &["b"]), (&["a"], &["b"])]);
    let found = reachable(&segment(&["a"]), &map);
    assert_eq!(found, vec![segment(&["b"])]);
}

// INVENTORY: graph.6.6
#[test]
fn reach_empty() {
    let map = adjacency(&[]);
    assert!(reachable(&segment(&["missing"]), &map).is_empty());
}

// INVENTORY: graph.6.7
#[test]
fn reach_self_edge() {
    let map = adjacency(&[(&["a"], &["a"])]);
    assert!(reachable(&segment(&["a"]), &map).is_empty());
}
