use serde_json::Value;
use std::io::Write;
use std::process::{Command, Stdio};

const BINARY: &str = env!("CARGO_BIN_EXE_computer-use-linux");

#[test]
fn actp_cli_catalog_default_outputs_valid_json() {
    let output = Command::new(BINARY)
        .arg("actp")
        .output()
        .expect("failed to execute computer-use-linux actp");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let parsed: Value =
        serde_json::from_slice(&output.stdout).expect("stdout must be valid JSON catalog");
    assert_eq!(parsed["ok"], true);
    assert_eq!(parsed["mode"], "catalog");
    assert!(parsed["total_tools"].as_u64().unwrap_or(0) >= 19);
}

#[test]
fn actp_cli_plan_executes_and_blocks_escape() {
    let ok_out = Command::new(BINARY)
        .args([
            "actp",
            "--plan",
            r#"d = desktop.doctor(); return get(d, "readiness")"#,
        ])
        .output()
        .expect("failed to run actp --plan");
    assert!(ok_out.status.success());
    let parsed: Value = serde_json::from_slice(&ok_out.stdout).expect("valid JSON");
    assert_eq!(parsed["ok"], true);
    assert!(parsed["cap"]
        .as_str()
        .unwrap_or("")
        .starts_with("cap://"));

    let blocked_out = Command::new(BINARY)
        .args(["actp", "--plan", "import os\nreturn desktop.doctor()"])
        .output()
        .expect("failed to run blocked actp --plan");
    assert!(blocked_out.status.success());
    let blocked: Value = serde_json::from_slice(&blocked_out.stdout).expect("valid JSON");
    assert_eq!(blocked["ok"], false);
    assert!(blocked["code"].as_str().is_some());
}

#[test]
fn actp_cli_stdio_handles_find_run_and_stats() {
    let mut child = Command::new(BINARY)
        .args(["actp", "--stdio", "--caller", "test_agent"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn actp --stdio");

    {
        let stdin = child.stdin.as_mut().expect("stdin");
        writeln!(
            stdin,
            r#"{{"op":"find","query":"list windows","detail":"compact","k":3}}"#
        )
        .unwrap();
        writeln!(
            stdin,
            r#"{{"op":"run","plan":"d = desktop.doctor(); return get(d, \"readiness\")"}}"#
        )
        .unwrap();
        writeln!(stdin, r#"{{"op":"stats"}}"#).unwrap();
    }

    let output = child.wait_with_output().expect("wait_with_output");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8(output.stdout).expect("utf8 stdout");
    let lines: Vec<Value> = stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("valid JSON line"))
        .collect();
    assert_eq!(lines.len(), 3, "expected 3 JSON-line responses");

    // 1. find response
    assert_eq!(lines[0]["ok"], true);
    let tools = lines[0]["tools"].as_array().expect("tools array");
    assert!(tools.iter().any(|t| t["name"] == "desktop.list_windows"));

    // 2. run response
    assert_eq!(lines[1]["ok"], true);
    assert!(lines[1]["cap"]
        .as_str()
        .unwrap_or("")
        .starts_with("cap://"));

    // 3. stats response
    assert_eq!(lines[2]["ok"], true);
    assert_eq!(lines[2]["caller_principal"], "test_agent");
    assert!(lines[2]["cas"]["ram_bytes"].as_u64().unwrap_or(0) > 0);
}
