use std::path::Path;

use serde_json::{json, Value};

use super::*;
use crate::test_support::{env_lock, read, write_script, PathGuard, TempDir, VarGuard};

const STUB: &str = r#"#!/bin/sh
capture=$NIXD_CAPTURE
scenario=$NIXD_SCENARIO

record() { printf '%s' "$2" > "$capture/$1"; }
event() { printf '%s\n' "$1" >> "$capture/events.log"; }
write_msg() { printf 'Content-Length: %d\r\n\r\n%s' "${#1}" "$1"; }
read_msg() {
  length=""
  while IFS= read -r line; do
    line=$(printf '%s' "$line" | tr -d '\r')
    [ -z "$line" ] && break
    case "$line" in
      Content-Length:*) length=${line#Content-Length: } ;;
    esac
  done
  length=$(printf '%s' "$length" | tr -d '[:space:]')
  [ -n "$length" ] && dd bs=1 count="$length" 2>/dev/null
}

printf '%s\n' "$@" > "$capture/argv.txt"
printf '%s' "$$" > "$capture/pid.txt"

case "$scenario" in
  close) exit 0 ;;
  no_length)
    read_msg >/dev/null
    printf 'Content-Type: application/json\r\n\r\n'
    exit 0
    ;;
  log_stdin)
    IFS= read -r header
    printf '%s\r\n\r\n' "$header" > "$capture/stdin.bin"
    exit 0
    ;;
esac

[ "$scenario" = stderr ] && printf 'stub noise on stderr\n' >&2

initialize=$(read_msg)
record initialize.json "$initialize"
event 'recv initialize'

case "$scenario" in
  init_only) exit 0 ;;
  hung_handshake) sleep 3600 ;;
esac

case "$scenario" in
  workspace)
    write_msg '{"jsonrpc":"2.0","id":10,"method":"workspace/configuration","params":{"items":[{},{}]}}'
    record server_reply.json "$(read_msg)"
    ;;
  unknown)
    write_msg '{"jsonrpc":"2.0","id":99,"method":"stub/unknown","params":{}}'
    record server_reply.json "$(read_msg)"
    ;;
esac

write_msg '{"jsonrpc":"2.0","id":1,"result":{"capabilities":{}}}'
event 'sent initialize response'

record initialized.json "$(read_msg)"
event 'recv initialized'

[ "$scenario" = no_reply ] && sleep 3600

record didopen.json "$(read_msg)"
record hover.json "$(read_msg)"

case "$scenario" in
  server_before_hover)
    write_msg '{"jsonrpc":"2.0","id":77,"method":"stub/request","params":{}}'
    record server_reply.json "$(read_msg)"
    ;;
esac

case "$scenario" in
  ids_3_then_2)
    write_msg '{"jsonrpc":"2.0","id":3,"result":{"contents":"three"}}'
    write_msg '{"jsonrpc":"2.0","id":2,"result":{"contents":"two"}}'
    ;;
  missing_result)
    write_msg '{"jsonrpc":"2.0","id":2}'
    ;;
  *)
    write_msg '{"jsonrpc":"2.0","id":2,"result":{"contents":"stub hover"}}'
    ;;
esac

case "$scenario" in
  hover_exit) exit 0 ;;
  hover_sleep) sleep 3600 ;;
esac
"#;

fn run_stub(
    scenario: &str,
    flake: &str,
    target: &str,
    option_path: &str,
) -> (Result<String, String>, TempDir) {
    let _lock = env_lock();
    let dir = TempDir::new("nixd-stub");
    let capture = dir.mkdir("capture");
    let bin = dir.mkdir("bin");
    write_script(&bin, "nixd", STUB);
    let _path = PathGuard::prepend(&bin);
    let _capture = VarGuard::set("NIXD_CAPTURE", capture.to_str().unwrap());
    let _scenario = VarGuard::set("NIXD_SCENARIO", scenario);
    let result = query_hover(flake, target, option_path);
    (result, dir)
}

fn json_file(dir: &TempDir, name: &str) -> Value {
    let text = read(&dir.file(&format!("capture/{name}")));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{name}: {error}: {text}"))
}

fn text_file(dir: &TempDir, name: &str) -> String {
    read(&dir.file(&format!("capture/{name}")))
}

fn pointer<'a>(value: &'a Value, path: &str) -> &'a Value {
    value
        .pointer(path)
        .unwrap_or_else(|| panic!("missing pointer {path} in {value}"))
}

// INVENTORY: nixd.2.1
#[test]
fn options_fp() {
    assert_eq!(
        options_expr("/f", "fp").as_deref(),
        Some("(builtins.getFlake \"/f\").debug.options")
    );
}

// INVENTORY: nixd.2.2
#[test]
fn options_nixos() {
    assert_eq!(
        options_expr("/f", "nixos:host").as_deref(),
        Some("(builtins.getFlake \"/f\").nixosConfigurations.\"host\".options")
    );
}

// INVENTORY: nixd.2.3
#[test]
fn options_home() {
    assert_eq!(
        options_expr("/f", "home:user").as_deref(),
        Some("(builtins.getFlake \"/f\").homeConfigurations.\"user\".options")
    );
}

// INVENTORY: nixd.2.4
#[test]
fn options_hm() {
    assert_eq!(
        options_expr("/f", "hm:host").as_deref(),
        Some(
            "(builtins.getFlake \"/f\").nixosConfigurations.\"host\".options.home-manager.users.type.getSubOptions []"
        )
    );
}

// INVENTORY: nixd.2.5
#[test]
fn options_darwin() {
    assert_eq!(
        options_expr("/f", "darwin:host").as_deref(),
        Some("(builtins.getFlake \"/f\").darwinConfigurations.\"host\".options")
    );
}

// INVENTORY: nixd.2.6
#[test]
fn options_unknown() {
    assert_eq!(options_expr("/f", "bogus:host"), None);
}

// INVENTORY: nixd.2.7
#[test]
fn options_missing_host() {
    assert_eq!(options_expr("/f", "nixos"), None);
}

// INVENTORY: nixd.2.8
#[test]
fn options_escape() {
    let expression = options_expr("/a\\b\"c", "fp").unwrap();
    assert!(expression.contains("\\\\"), "{expression}");
    assert!(expression.contains("\\\""), "{expression}");
}

// INVENTORY: nixd.3.1
#[test]
fn spawns_with_config() {
    let (_, dir) = run_stub("close", "/f", "nixos:host", "services.x");
    let argv: Vec<String> = text_file(&dir, "argv.txt")
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(argv[0], "--config");
    let config = argv[1].as_str();
    assert!(serde_json::from_str::<Value>(config).is_ok());
}

// INVENTORY: nixd.3.2
#[test]
fn config_nixpkgs_expr() {
    let (_, dir) = run_stub("close", "/f", "nixos:host", "services.x");
    let argv: Vec<String> = text_file(&dir, "argv.txt")
        .lines()
        .map(str::to_string)
        .collect();
    let config: Value = serde_json::from_str(&argv[1]).unwrap();
    assert_eq!(
        pointer(&config, "/nixpkgs/expr"),
        &json!("import <nixpkgs> { }")
    );
}

// INVENTORY: nixd.3.3
#[test]
fn config_option_expr() {
    let (_, dir) = run_stub("close", "/f", "nixos:host", "services.x");
    let argv: Vec<String> = text_file(&dir, "argv.txt")
        .lines()
        .map(str::to_string)
        .collect();
    let config: Value = serde_json::from_str(&argv[1]).unwrap();
    assert_eq!(
        pointer(&config, "/options/main/expr"),
        &json!(options_expr("/f", "nixos:host").unwrap())
    );
}

// INVENTORY: nixd.3.4
#[test]
fn stderr_null() {
    let (result, _dir) = run_stub("stderr", "/f", "nixos:host", "services.x");
    let hover = result.unwrap();
    assert!(!hover.contains("stub noise"), "{hover}");
}

// INVENTORY: nixd.3.5
#[test]
fn content_length_framing() {
    let (_, dir) = run_stub("log_stdin", "/f", "nixos:host", "services.x");
    let bytes = std::fs::read(dir.file("capture/stdin.bin")).unwrap();
    assert!(bytes.starts_with(b"Content-Length: "));
    assert!(bytes.windows(4).any(|window| window == b"\r\n\r\n"));
}

// INVENTORY: nixd.3.6
#[test]
fn initialize_fields() {
    let (_, dir) = run_stub("init_only", "/f", "nixos:host", "services.x");
    let initialize = json_file(&dir, "initialize.json");
    assert_eq!(pointer(&initialize, "/id"), &json!(1));
    assert_eq!(
        pointer(&initialize, "/params/processId"),
        &json!(std::process::id())
    );
    assert_eq!(pointer(&initialize, "/params/rootUri"), &Value::Null);
}

// INVENTORY: nixd.3.7
#[test]
fn workspace_configuration_reply() {
    let (_, dir) = run_stub("workspace", "/f", "nixos:host", "services.x");
    let reply = json_file(&dir, "server_reply.json");
    assert_eq!(pointer(&reply, "/id"), &json!(10));
    let result = pointer(&reply, "/result").as_array().unwrap();
    assert_eq!(result.len(), 2);
    assert_eq!(result[0], result[1]);
    assert_eq!(
        pointer(&result[0], "/nixpkgs/expr"),
        &json!("import <nixpkgs> { }")
    );
}

// INVENTORY: nixd.3.8
#[test]
fn unknown_request_null() {
    let (_, dir) = run_stub("unknown", "/f", "nixos:host", "services.x");
    let reply = json_file(&dir, "server_reply.json");
    assert_eq!(pointer(&reply, "/id"), &json!(99));
    assert_eq!(pointer(&reply, "/result"), &Value::Null);
}

// INVENTORY: nixd.3.9
#[test]
fn initialized_order() {
    let (_, dir) = run_stub("hover", "/f", "nixos:host", "services.x");
    let events: Vec<String> = text_file(&dir, "events.log")
        .lines()
        .map(str::to_string)
        .collect();
    let initialize = events
        .iter()
        .position(|event| event == "recv initialize")
        .unwrap();
    let response = events
        .iter()
        .position(|event| event == "sent initialize response")
        .unwrap();
    let initialized = events
        .iter()
        .position(|event| event == "recv initialized")
        .unwrap();
    assert!(initialize < response);
    assert!(response < initialized);
}

// INVENTORY: nixd.3.10
#[test]
fn spawn_failure() {
    let _lock = env_lock();
    let dir = TempDir::new("nixd-missing");
    let _path = PathGuard::only(dir.path());
    let error = query_hover("/f", "nixos:host", "services.x").unwrap_err();
    assert!(error.starts_with("failed to start nixd: "), "{error}");
}

// INVENTORY: nixd.3.11
#[test]
fn eof_and_missing_length() {
    let (eof, _) = run_stub("close", "/f", "nixos:host", "services.x");
    assert!(eof.unwrap_err().contains("nixd closed the connection"));
    let (missing, _) = run_stub("no_length", "/f", "nixos:host", "services.x");
    assert!(missing.unwrap_err().contains("missing Content-Length"));
}

// INVENTORY: nixd.4.1
#[test]
fn didopen_uri() {
    let (_, dir) = run_stub("hover", "/f", "nixos:host", "services.x");
    let didopen = json_file(&dir, "didopen.json");
    assert_eq!(
        pointer(&didopen, "/params/textDocument/uri"),
        &json!("file:///tmp/nix-regedit/synthetic.nix")
    );
}

// INVENTORY: nixd.4.2
#[test]
fn didopen_text() {
    let (_, dir) = run_stub("hover", "/f", "nixos:host", "services.x");
    let didopen = json_file(&dir, "didopen.json");
    assert_eq!(
        pointer(&didopen, "/params/textDocument/text"),
        &json!("{ ... }: {\n  services.x = null;\n}\n")
    );
}

// INVENTORY: nixd.4.3
#[test]
fn didopen_language() {
    let (_, dir) = run_stub("hover", "/f", "nixos:host", "services.x");
    let didopen = json_file(&dir, "didopen.json");
    assert_eq!(
        pointer(&didopen, "/params/textDocument/languageId"),
        &json!("nix")
    );
    assert_eq!(pointer(&didopen, "/params/textDocument/version"), &json!(1));
}

// INVENTORY: nixd.4.4
#[test]
fn hover_line() {
    let (_, dir) = run_stub("hover", "/f", "nixos:host", "services.x");
    let hover = json_file(&dir, "hover.json");
    assert_eq!(pointer(&hover, "/params/position/line"), &json!(1));
}

// INVENTORY: nixd.4.5
#[test]
fn hover_leaf_char() {
    let (_, dir) = run_stub("hover", "/f", "nixos:host", "environment.systemPackages");
    let hover = json_file(&dir, "hover.json");
    assert_eq!(pointer(&hover, "/params/position/character"), &json!(14));
}

// INVENTORY: nixd.4.6
#[test]
fn hover_id_two() {
    let (_, dir) = run_stub("hover", "/f", "nixos:host", "services.x");
    let hover = json_file(&dir, "hover.json");
    assert_eq!(pointer(&hover, "/id"), &json!(2));
}

// INVENTORY: nixd.4.7
#[test]
fn server_request_while_waiting() {
    let (result, dir) = run_stub("server_before_hover", "/f", "nixos:host", "services.x");
    assert!(result.is_ok());
    let reply = json_file(&dir, "server_reply.json");
    assert_eq!(pointer(&reply, "/id"), &json!(77));
    assert_eq!(pointer(&reply, "/result"), &Value::Null);
}

// INVENTORY: nixd.4.8
#[test]
fn stops_at_id_two() {
    let (result, _) = run_stub("ids_3_then_2", "/f", "nixos:host", "services.x");
    assert_eq!(result.unwrap(), "two");
}

// INVENTORY: nixd.4.9
#[test]
fn missing_result_null() {
    let (result, _) = run_stub("missing_result", "/f", "nixos:host", "services.x");
    assert_eq!(result.unwrap(), "");
}

// INVENTORY: nixd.5.1
#[test]
#[ignore = "waits for the 30 second nixd watchdog"]
fn watchdog_thirty_seconds() {
    let start = std::time::Instant::now();
    let (result, _dir) = run_stub("no_reply", "/f", "nixos:host", "services.x");
    assert!(result.is_err());
    assert!(start.elapsed() >= std::time::Duration::from_secs(29));
}

// INVENTORY: nixd.5.2
#[test]
#[ignore = "waits for the 30 second nixd watchdog"]
fn watchdog_kills_child() {
    let (result, dir) = run_stub("no_reply", "/f", "nixos:host", "services.x");
    assert!(result.is_err());
    let pid = text_file(&dir, "pid.txt").trim().parse::<u64>().unwrap();
    assert!(!Path::new(&format!("/proc/{pid}")).exists());
}

// INVENTORY: nixd.5.3
#[test]
fn watchdog_ignores_kill_error() {
    let (result, _) = run_stub("hover_exit", "/f", "nixos:host", "services.x");
    assert_eq!(result.unwrap(), "stub hover");
}

// INVENTORY: nixd.5.4
#[test]
#[ignore = "waits for the 30 second nixd watchdog"]
fn watchdog_hung_handshake() {
    let start = std::time::Instant::now();
    let (result, _dir) = run_stub("hung_handshake", "/f", "nixos:host", "services.x");
    assert!(result.is_err());
    assert!(start.elapsed() >= std::time::Duration::from_secs(29));
}

// INVENTORY: nixd.5.5
#[test]
fn watchdog_detached() {
    let start = std::time::Instant::now();
    let (result, dir) = run_stub("hover_sleep", "/f", "nixos:host", "services.x");
    assert_eq!(result.unwrap(), "stub hover");
    assert!(start.elapsed() < std::time::Duration::from_secs(60));
    let pid = text_file(&dir, "pid.txt").trim().parse::<u64>().unwrap();
    let _ = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(format!("kill -9 {pid}"))
        .status();
}

// INVENTORY: nixd.5.6
#[test]
fn watchdog_after_exit() {
    let (result, _) = run_stub("hover_exit", "/f", "nixos:host", "services.x");
    assert_eq!(result.unwrap(), "stub hover");
}

// INVENTORY: nixd.6.1
#[test]
fn hover_null() {
    assert_eq!(render_hover(&Value::Null), "");
}

// INVENTORY: nixd.6.2
#[test]
fn hover_string() {
    assert_eq!(render_hover(&json!({"contents": "docs"})), "docs");
}

// INVENTORY: nixd.6.3
#[test]
fn hover_object_value() {
    assert_eq!(
        render_hover(&json!({"contents": {"value": "hello"}})),
        "hello"
    );
}

// INVENTORY: nixd.6.4
#[test]
fn hover_object_no_value() {
    assert_eq!(render_hover(&json!({"contents": {}})), "");
}

// INVENTORY: nixd.6.5
#[test]
fn hover_array_strings() {
    assert_eq!(
        render_hover(&json!({"contents": ["one", "two"]})),
        "one\ntwo"
    );
}

// INVENTORY: nixd.6.6
#[test]
fn hover_array_objects() {
    assert_eq!(
        render_hover(&json!({"contents": [{"value": "one"}, {"value": "two"}]})),
        "one\ntwo"
    );
}

// INVENTORY: nixd.6.7
#[test]
fn hover_array_drops_numbers() {
    assert_eq!(
        render_hover(&json!({"contents": ["one", 42, {"value": "two"}]})),
        "one\ntwo"
    );
}

// INVENTORY: nixd.6.8
#[test]
fn hover_no_contents() {
    assert_eq!(render_hover(&json!({})), "");
}

// INVENTORY: nixd.6.9
#[test]
fn hover_empty_array() {
    assert_eq!(render_hover(&json!({"contents": []})), "");
}

// INVENTORY: nixd.6.10
#[test]
fn hover_number() {
    assert_eq!(render_hover(&json!({"contents": 5})), "");
}
