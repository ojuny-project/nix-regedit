use super::*;

fn record(segments: &[&str], value: &str) -> Record {
    Record {
        segments: segments.iter().map(|part| part.to_string()).collect(),
        value: value.to_string(),
        ..Record::default()
    }
}

fn node<'a>(levels: &'a HashMap<String, Vec<Node>>, parent: &str, path: &str) -> &'a Node {
    levels[parent]
        .iter()
        .find(|node| node.path == path)
        .unwrap_or_else(|| panic!("missing node {path} under {parent}"))
}

// INVENTORY: tree.1.1
#[test]
fn levels_prefixes() {
    let levels = build_levels(&[record(&["a", "b", "c"], "1")]);
    assert!(levels.contains_key(""));
    assert!(levels.contains_key("a"));
    assert!(levels.contains_key("a.b"));
}

// INVENTORY: tree.1.2
#[test]
fn levels_root_child() {
    let levels = build_levels(&[record(&["a", "b", "c"], "1")]);
    let root = node(&levels, "", "a");
    assert_eq!(root.ty, "namespace");
    assert_eq!(root.name, "a");
}

// INVENTORY: tree.1.3
#[test]
fn levels_intermediate() {
    let levels = build_levels(&[record(&["a", "b", "c"], "1")]);
    let intermediate = node(&levels, "a", "a.b");
    assert_eq!(intermediate.ty, "namespace");
}

// INVENTORY: tree.1.4
#[test]
fn levels_leaf() {
    let levels = build_levels(&[record(&["a", "b", "c"], "1")]);
    let leaf = node(&levels, "a.b", "a.b.c");
    assert_eq!(leaf.ty, "key");
    assert_eq!(leaf.name, "c");
}

// INVENTORY: tree.1.5
#[test]
fn levels_path() {
    let levels = build_levels(&[record(&["a", "b", "c"], "1")]);
    assert_eq!(node(&levels, "a", "a.b").path, "a.b");
}

// INVENTORY: tree.1.6
#[test]
fn levels_shared_parent() {
    let levels = build_levels(&[record(&["a", "b", "c"], "1"), record(&["a", "b", "d"], "2")]);
    let parent = &levels["a.b"];
    assert_eq!(parent.len(), 2);
    assert!(parent.iter().any(|node| node.name == "c"));
    assert!(parent.iter().any(|node| node.name == "d"));
}

// INVENTORY: tree.1.7
#[test]
fn levels_empty() {
    assert!(build_levels(&[]).is_empty());
}

// INVENTORY: tree.2.1
#[test]
fn merge_same_path() {
    let levels = build_levels(&[record(&["a", "b"], "1"), record(&["a", "b"], "2")]);
    assert_eq!(levels["a"].len(), 1);
}

// INVENTORY: tree.2.2
#[test]
fn merge_keeps_records() {
    let levels = build_levels(&[record(&["a", "b"], "1"), record(&["a", "b"], "2")]);
    assert_eq!(levels["a"][0].records.len(), 2);
}

// INVENTORY: tree.2.3
#[test]
fn merge_first_value() {
    let levels = build_levels(&[
        record(&["a", "b"], "\"first\""),
        record(&["a", "b"], "\"second\""),
    ]);
    assert_eq!(levels["a"][0].value.as_deref(), Some("\"first\""));
}

// INVENTORY: tree.2.4
#[test]
fn namespace_beats_key() {
    let levels = build_levels(&[record(&["a", "b"], "1"), record(&["a", "b", "c"], "2")]);
    let merged = node(&levels, "a", "a.b");
    assert_eq!(merged.ty, "namespace");
}

// INVENTORY: tree.2.5
#[test]
fn key_then_namespace() {
    let levels = build_levels(&[record(&["a", "b"], "1"), record(&["a", "b", "c"], "2")]);
    assert_eq!(node(&levels, "a", "a.b").ty, "namespace");
}

// INVENTORY: tree.2.6
#[test]
fn namespace_drops_key_records() {
    let levels = build_levels(&[record(&["a", "b", "c"], "2"), record(&["a", "b"], "1")]);
    assert!(node(&levels, "a", "a.b").records.is_empty());
}

// INVENTORY: tree.2.7
#[test]
fn distinct_paths() {
    let levels = build_levels(&[record(&["a", "b"], "1"), record(&["a", "c"], "2")]);
    assert_eq!(levels["a"].len(), 2);
}
