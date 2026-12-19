use std::path::PathBuf;

use jotter_ipc::{ExportFormat, IpcError, IpcRequest, IpcResponse, IpcRouter, ResponseResult};
use serde_json::json;

fn encode(value: serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&value).unwrap()
}

fn ping(id: u64) -> serde_json::Value {
    json!({"v": 1, "id": id, "type": "ping", "payload": {}})
}

#[test]
fn valid_ping_returns_pong_with_same_id() {
    let temp = tempfile::tempdir().unwrap();
    let mut router = IpcRouter::new(vec![temp.path().to_path_buf()]);

    let response = router.handle_bytes(&encode(ping(7))).unwrap();

    assert_eq!(
        response,
        IpcResponse {
            v: 1,
            id: 7,
            result: ResponseResult::Pong,
        }
    );
}

#[test]
fn duplicate_id_is_rejected_so_valid_ipc_arrives_once() {
    let temp = tempfile::tempdir().unwrap();
    let mut router = IpcRouter::new(vec![temp.path().to_path_buf()]);

    router.handle_bytes(&encode(ping(1))).unwrap();
    let error = router.handle_bytes(&encode(ping(1))).unwrap_err();

    assert!(matches!(error, IpcError::DuplicateId { id: 1 }));
}

#[test]
fn malformed_json_is_rejected() {
    let temp = tempfile::tempdir().unwrap();
    let mut router = IpcRouter::new(vec![temp.path().to_path_buf()]);

    let error = router.handle_bytes(b"{not json").unwrap_err();

    assert!(matches!(error, IpcError::MalformedJson { .. }));
}

#[test]
fn unsupported_version_is_rejected() {
    let temp = tempfile::tempdir().unwrap();
    let mut router = IpcRouter::new(vec![temp.path().to_path_buf()]);
    let message = json!({"v": 99, "id": 1, "type": "ping", "payload": {}});

    let error = router.handle_bytes(&encode(message)).unwrap_err();

    assert!(matches!(error, IpcError::UnsupportedVersion { version: 99 }));
}

#[test]
fn oversized_message_is_rejected_before_parsing() {
    let temp = tempfile::tempdir().unwrap();
    let mut router = IpcRouter::new(vec![temp.path().to_path_buf()]).with_limit(64);
    let mut bytes = encode(ping(1));
    bytes.resize(65, b' ');

    let error = router.handle_bytes(&bytes).unwrap_err();

    assert!(matches!(error, IpcError::TooLarge { limit: 64, .. }));
}

#[test]
fn open_file_inside_allowed_root_is_accepted() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("doc.md");
    std::fs::write(&path, "# doc\n").unwrap();
    let mut router = IpcRouter::new(vec![temp.path().to_path_buf()]);
    let message = json!({
        "v": 1,
        "id": 2,
        "type": "open_file",
        "payload": {"path": path}
    });

    let response = router.handle_bytes(&encode(message)).unwrap();

    assert_eq!(response.result, ResponseResult::Accepted);
}

#[test]
fn open_file_outside_allowed_root_is_rejected() {
    let temp = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let path = outside.path().join("doc.md");
    std::fs::write(&path, "# doc\n").unwrap();
    let mut router = IpcRouter::new(vec![temp.path().to_path_buf()]);
    let message = json!({
        "v": 1,
        "id": 3,
        "type": "open_file",
        "payload": {"path": path}
    });

    let error = router.handle_bytes(&encode(message)).unwrap_err();

    assert!(matches!(error, IpcError::PathNotAllowed { .. }));
}

#[test]
fn allowed_roots_can_be_extended() {
    let temp = tempfile::tempdir().unwrap();
    let selected = tempfile::tempdir().unwrap();
    let path = selected.path().join("chosen.md");
    std::fs::write(&path, "chosen\n").unwrap();
    let mut router = IpcRouter::new(vec![temp.path().to_path_buf()]);
    let message = json!({
        "v": 1,
        "id": 40,
        "type": "open_file",
        "payload": {"path": path}
    });
    assert!(router.handle_bytes(&encode(message.clone())).is_err());

    router.add_allowed_root(selected.path().to_path_buf());
    let response = router.handle_bytes(&encode(message)).unwrap();
    assert_eq!(response.result, ResponseResult::Accepted);
}

#[test]
fn sensitive_paths_are_rejected() {
    let temp = tempfile::tempdir().unwrap();
    let ssh = temp.path().join(".ssh");
    std::fs::create_dir_all(&ssh).unwrap();
    let path = ssh.join("id_rsa");
    std::fs::write(&path, "private").unwrap();
    let mut router = IpcRouter::new(vec![temp.path().to_path_buf()]);
    let message = json!({
        "v": 1,
        "id": 4,
        "type": "open_file",
        "payload": {"path": path}
    });

    let error = router.handle_bytes(&encode(message)).unwrap_err();

    assert!(matches!(error, IpcError::PathNotAllowed { .. }));
}

#[test]
fn path_traversal_is_rejected() {
    let temp = tempfile::tempdir().unwrap();
    let mut router = IpcRouter::new(vec![temp.path().to_path_buf()]);
    let path = temp.path().join("..").join("escape.md");
    let message = json!({
        "v": 1,
        "id": 5,
        "type": "save_file",
        "payload": {"path": path, "contents": "x"}
    });

    let error = router.handle_bytes(&encode(message)).unwrap_err();

    assert!(matches!(error, IpcError::PathNotAllowed { .. }));
}

#[test]
fn unknown_message_type_is_a_schema_error() {
    let temp = tempfile::tempdir().unwrap();
    let mut router = IpcRouter::new(vec![temp.path().to_path_buf()]);
    let message = json!({"v": 1, "id": 6, "type": "launch_missiles", "payload": {}});

    let error = router.handle_bytes(&encode(message)).unwrap_err();

    assert!(matches!(error, IpcError::InvalidSchema { .. }));
}

#[test]
fn missing_required_payload_field_is_a_schema_error() {
    let temp = tempfile::tempdir().unwrap();
    let mut router = IpcRouter::new(vec![temp.path().to_path_buf()]);
    let message = json!({"v": 1, "id": 7, "type": "save_file", "payload": {"path": "x.md"}});

    let error = router.handle_bytes(&encode(message)).unwrap_err();

    assert!(matches!(error, IpcError::InvalidSchema { .. }));
}

#[test]
fn invalid_request_does_not_consume_the_id() {
    let temp = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let mut router = IpcRouter::new(vec![temp.path().to_path_buf()]);
    let bad = json!({
        "v": 1,
        "id": 8,
        "type": "open_file",
        "payload": {"path": outside.path().join("x.md")}
    });
    assert!(router.handle_bytes(&encode(bad)).is_err());

    let good = ping(8);
    let response = router.handle_bytes(&encode(good)).unwrap();
    assert_eq!(response.result, ResponseResult::Pong);
}

#[test]
fn request_enum_and_response_round_trip_through_json() {
    let request = IpcRequest::Export {
        path: PathBuf::from("out.html"),
        format: ExportFormat::Html,
        styled: true,
    };
    let message = json!({
        "v": 1,
        "id": 9,
        "type": "export",
        "payload": {"path": "out.html", "format": "html", "styled": true}
    });
    let decoded: jotter_ipc::IpcMessage = serde_json::from_value(message).unwrap();
    assert_eq!(decoded.request, request);
    assert_eq!(decoded.v, 1);
    assert_eq!(decoded.id, 9);

    let response = IpcResponse {
        v: 1,
        id: 9,
        result: ResponseResult::Accepted,
    };
    let encoded = serde_json::to_value(&response).unwrap();
    assert_eq!(encoded["result"], json!({"status": "accepted"}));
}

#[test]
fn error_codes_are_stable_for_reporting() {
    let temp = tempfile::tempdir().unwrap();
    let mut router = IpcRouter::new(vec![temp.path().to_path_buf()]);
    let error = router.handle_bytes(b"{").unwrap_err();
    assert_eq!(error.code(), "malformed_json");
    assert!(!error.to_string().is_empty());
}