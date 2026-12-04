use super::*;

// INVENTORY: editor.7.1
// INVENTORY: editor.7.2
// INVENTORY: editor.7.3
// INVENTORY: editor.7.4
// INVENTORY: editor.7.5
// INVENTORY: editor.7.7
// INVENTORY: editor.7.8
// INVENTORY: editor.7.9
// INVENTORY: editor.7.10
#[test]
fn classifies_literals() {
    assert_eq!(classify("true"), ValueKind::Bool);
    assert_eq!(classify("false"), ValueKind::Bool);
    assert_eq!(classify("42"), ValueKind::Int);
    assert_eq!(classify("-3"), ValueKind::Int);
    assert_eq!(classify("1.5"), ValueKind::Float);
    assert_eq!(classify("\"hi\""), ValueKind::String);
    assert_eq!(classify("[ a b c ]"), ValueKind::List);
    assert_eq!(classify("{ a = 1; }"), ValueKind::AttrSet);
    assert_eq!(classify("null"), ValueKind::Null);
    assert_eq!(classify("{ x, ... }: x"), ValueKind::Function);
    assert_eq!(classify("with pkgs; [ a ]"), ValueKind::List);
}

// INVENTORY: editor.5.5
// INVENTORY: editor.5.7
#[test]
fn list_round_trip() {
    let items = list_items("[ pkgs.wget \"x\" 1 ]").unwrap();
    assert_eq!(items, vec!["pkgs.wget", "\"x\"", "1"]);
    assert_eq!(serialize_list(&items), "[ pkgs.wget \"x\" 1 ]");
    assert_eq!(serialize_list(&[]), "[]");
}

// INVENTORY: nixd.7.1
// INVENTORY: nixd.7.2
// INVENTORY: nixd.7.5
#[test]
fn parses_nixd_type() {
    assert_eq!(
        extract_type("### foo\n\n_Type:_\nboolean\n"),
        Some("boolean".to_string())
    );
    assert_eq!(
        extract_type("**Type:** list of string\n"),
        Some("list of string".to_string())
    );
    assert_eq!(kind_from_type_string("list of string"), ValueKind::List);
    assert_eq!(kind_from_type_string("boolean"), ValueKind::Bool);
    assert_eq!(kind_from_type_string("signed integer"), ValueKind::Int);
}

// INVENTORY: nixd.7.3
#[test]
fn parses_nixd_2x_hover() {
    let hover =
        "listOf (list of package)\n\nThe set of packages that appear in /run/current-system/sw.";
    assert_eq!(
        extract_type(hover),
        Some("listOf (list of package)".to_string())
    );
    assert_eq!(
        kind_from_type_string("listOf (list of package)"),
        ValueKind::List
    );
    let string_hover = "strMatching \"^\\$\" (string matching the pattern)\n\nDocs";
    assert_eq!(
        kind_from_type_string(&extract_type(string_hover).unwrap()),
        ValueKind::String
    );
}

// INVENTORY: editor.7.6
#[test]
fn classifies_exponent() {
    assert_eq!(classify("1.0e3"), ValueKind::Float);
    assert_eq!(classify("1.0E3"), ValueKind::Float);
}

// INVENTORY: editor.7.11
#[test]
fn classifies_other() {
    assert_eq!(classify("someIdent"), ValueKind::Other);
    assert_eq!(classify("a + b"), ValueKind::Other);
}

// INVENTORY: editor.7.12
#[test]
fn label_table() {
    let labels = [
        (ValueKind::Bool, "boolean", true),
        (ValueKind::Int, "integer", true),
        (ValueKind::Float, "float", true),
        (ValueKind::String, "string", true),
        (ValueKind::List, "list", true),
        (ValueKind::AttrSet, "attribute set", true),
        (ValueKind::Null, "null", false),
        (ValueKind::Function, "function", false),
        (ValueKind::Other, "expression", false),
    ];
    for (kind, label, concrete) in labels {
        assert_eq!(kind.label(), label);
        assert_eq!(kind.is_concrete(), concrete, "{label}");
    }
}

// INVENTORY: nixd.7.4
#[test]
fn type_hash_line() {
    assert_eq!(extract_type("## Heading\n\nbody"), None);
}

// INVENTORY: nixd.7.6
#[test]
fn type_bool_spelling() {
    assert_eq!(kind_from_type_string("boolean"), ValueKind::Bool);
    assert_eq!(kind_from_type_string("bool"), ValueKind::Bool);
}

// INVENTORY: nixd.7.7
#[test]
fn type_floating() {
    assert_eq!(kind_from_type_string("floating point"), ValueKind::Float);
}

// INVENTORY: nixd.7.8
#[test]
fn type_int_spelling() {
    assert_eq!(kind_from_type_string("signed integer"), ValueKind::Int);
    assert_eq!(kind_from_type_string("int"), ValueKind::Int);
}

// INVENTORY: nixd.7.9
#[test]
fn type_attrset() {
    assert_eq!(kind_from_type_string("attribute set"), ValueKind::AttrSet);
    assert_eq!(kind_from_type_string("submodule"), ValueKind::AttrSet);
}

// INVENTORY: nixd.7.10
#[test]
fn type_string_path_package() {
    assert_eq!(kind_from_type_string("string"), ValueKind::String);
    assert_eq!(kind_from_type_string("path"), ValueKind::String);
    assert_eq!(kind_from_type_string("package"), ValueKind::String);
    assert_eq!(kind_from_type_string("null"), ValueKind::Null);
}

// INVENTORY: nixd.7.11
#[test]
fn type_unknown() {
    assert_eq!(kind_from_type_string("lambda"), ValueKind::Other);
}

// INVENTORY: nixd.7.12
#[test]
fn type_trim_punctuation() {
    assert_eq!(extract_type("**_boolean_**"), Some("boolean".to_string()));
    assert_eq!(extract_type("boolean:"), Some("boolean".to_string()));
}
