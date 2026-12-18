use arch_protocol::{MAX_FRAME, read_frame};
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn exchange(request: Value) -> Value {
    let mut process = Command::new(env!("CARGO_BIN_EXE_arch-core"))
        .arg("--stdio-once")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let bytes = serde_json::to_vec(&request).unwrap();
    let mut input = process.stdin.take().unwrap();
    input
        .write_all(&(bytes.len() as u32).to_be_bytes())
        .unwrap();
    input.write_all(&bytes).unwrap();
    drop(input);
    let output = process.wait_with_output().unwrap();
    assert!(output.status.success());
    let mut stream = output.stdout.as_slice();
    let reply = read_frame(&mut stream).unwrap();
    assert!(stream.is_empty());
    serde_json::from_slice(&reply).unwrap()
}

#[test]
fn studio_fixture_round_trip() {
    let request =
        serde_json::from_str(include_str!("../../../packages/protocol/hello.json")).unwrap();
    let expected: Value =
        serde_json::from_str(include_str!("../../../packages/protocol/reply.json")).unwrap();
    assert_eq!(exchange(request), expected);
}

#[test]
fn refuse_incompatible_versions_and_unknown_commands() {
    let mut req = json!({"v":1,"id":"測試","method":"system.hello","params":{"versions":[2]}});
    let reply = exchange(req.clone());
    assert_eq!(reply["id"], "測試");
    assert_eq!(reply["error"]["code"], "unsupported_version");
    assert!(reply.get("result").is_none());
    req["params"] = json!({"versions":[1],"extra":true});
    assert_eq!(exchange(req.clone())["error"]["code"], "invalid_request");
    req["params"] = json!({"versions":[1]});
    req["method"] = json!("run.start");
    assert_eq!(exchange(req)["error"]["code"], "invalid_request");
}

#[test]
fn reject_invalid_or_truncated_frames() {
    for size in [0, 4, MAX_FRAME as u32 + 1] {
        assert!(read_frame(&size.to_be_bytes()[..]).is_err());
    }
}
