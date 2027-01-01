use std::io::Write;
use std::process::{Command, Stdio};

fn ask(body: &[u8]) -> serde_json::Value {
    let mut process = Command::new(env!("CARGO_BIN_EXE_relais-assistant"))
        .arg("--ask")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    process.stdin.take().unwrap().write_all(body).unwrap();
    let result = process.wait_with_output().unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stderr.is_empty());
    let response: String = String::from_utf8(result.stdout).unwrap();
    assert_eq!(response.lines().count(), 1);
    assert!(!response.contains("texte fictif"));
    serde_json::from_str(&response).unwrap()
}
#[test]
fn rejects_commands_invalid_version_and_missing_pack_without_leaking_input() {
    let reason = relais_assistant::session::INVALID;
    assert_eq!(
        ask(b"{\"op\":\"run\",\"text\":\"texte fictif\"}\n")["error"],
        reason
    );
    assert_eq!(
        ask(b"{\"v\":2,\"question\":\"texte fictif\",\"sources\":[]}\n")["error"],
        reason
    );
    let response = ask(b"{\"v\":1,\"question\":\"texte fictif\",\"sources\":[]}\n");
    assert_ne!(response["error"], reason);
    assert!(
        response["error"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("pack")
    );
}

#[test]
fn cli_desktop_layout_and_navigation_do_not_start_a_product() {
    let mut process = Command::new(env!("CARGO_BIN_EXE_relais-assistant"))
        .arg("session")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let commands = r#"new
{"op":"view","change":{"action":"arrange","layout":"right","index":1}}
{"op":"view","change":{"action":"pin","index":1}}
{"op":"view","change":{"action":"close","index":1}}
{"op":"view","change":{"action":"undo"}}
desktop
journal
quit
"#;
    process
        .stdin
        .take()
        .unwrap()
        .write_all(commands.as_bytes())
        .unwrap();
    let answer = process.wait_with_output().unwrap();
    assert!(answer.status.success());
    let lines = String::from_utf8(answer.stdout).unwrap();
    let rows: Vec<serde_json::Value> = lines
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows[1]["value"]["panes"], serde_json::json!([1, 0]));
    assert_eq!(rows[2]["value"]["pinned"], serde_json::json!([1]));
    assert_eq!(rows[3]["code"], 2);
    assert_eq!(rows[5]["value"]["layout"], "single");
    assert_eq!(rows[6]["value"]["total"], 0);
}
