//! `lenstica mcp`: the MCP server an AI agent talks to over stdin/stdout,
//! one JSON-RPC 2.0 message per line.

mod common;

use common::Sandbox;
use serde_json::{Value, json};

/// Send these messages, close stdin, and return every reply by its id (and
/// the replies without one, in order).
fn exchange(sb: &Sandbox, messages: &[Value]) -> Vec<Value> {
    let mut input = String::new();
    for m in messages {
        input.push_str(&m.to_string());
        input.push('\n');
    }
    let run = sb.run_with_input(&["mcp"], &input);
    run.ok();
    run.stdout
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("not JSON-RPC ({e}): {l}")))
        .collect()
}

fn reply(replies: &[Value], id: impl Into<Value>) -> &Value {
    let id = id.into();
    replies
        .iter()
        .find(|r| r["id"] == id)
        .unwrap_or_else(|| panic!("no reply to {id}: {replies:#?}"))
}

/// The text of a `tools/call` result.
fn text(reply: &Value) -> &str {
    assert!(reply["error"].is_null(), "{reply:#}");
    reply["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("no text content: {reply:#}"))
}

fn call(id: i64, name: &str, arguments: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
           "params": {"name": name, "arguments": arguments}})
}

#[test]
fn handshake_and_tool_list() {
    let sb = Sandbox::new("mcp-handshake");
    let replies = exchange(
        &sb,
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                   "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                              "clientInfo": {"name": "test", "version": "0"}}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            json!({"jsonrpc": "2.0", "id": "three", "method": "ping"}),
        ],
    );
    // The notification gets no reply.
    assert_eq!(replies.len(), 3, "{replies:#?}");
    let init = reply(&replies, 1);
    assert_eq!(init["jsonrpc"], "2.0");
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init["result"]["serverInfo"]["name"], "lenstica");
    assert_eq!(
        init["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    assert!(init["result"]["capabilities"]["tools"].is_object());
    assert!(
        init["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("Never print or copy secret values")
    );

    let tools = reply(&replies, 2)["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "lenstica_status",
            "lenstica_findings",
            "lenstica_finding",
            "lenstica_prompt",
            "lenstica_assets",
            "lenstica_run",
            "lenstica_fix"
        ]
    );
    for tool in tools {
        assert!(!tool["description"].as_str().unwrap().is_empty());
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool:#}");
        // Required arguments are declared properties.
        for required in tool["inputSchema"]["required"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let name = required.as_str().unwrap();
            assert!(
                tool["inputSchema"]["properties"].get(name).is_some(),
                "{tool:#}"
            );
        }
    }
    assert_eq!(reply(&replies, "three")["result"], json!({}));
    // Only JSON-RPC went to stdout; nothing was written before the first request.
    assert!(
        !sb.state_home
            .join("lenstica")
            .join("findings.json")
            .exists()
    );
}

#[test]
fn an_unknown_protocol_version_gets_the_newest() {
    let sb = Sandbox::new("mcp-version");
    let replies = exchange(
        &sb,
        &[json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                 "params": {"protocolVersion": "1999-01-01"}})],
    );
    assert_eq!(
        reply(&replies, 1)["result"]["protocolVersion"],
        "2025-06-18"
    );
}

#[test]
fn malformed_and_unknown_messages_get_json_rpc_errors() {
    let sb = Sandbox::new("mcp-errors");
    let input = [
        "this is not json",
        "",
        "[]",
        "42",
        r#"{"jsonrpc":"2.0","id":7}"#,
        r#"{"jsonrpc":"2.0","id":8,"method":"no/such/method"}"#,
        r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"rm_rf"}}"#,
        r#"[{"jsonrpc":"2.0","id":10,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/x"},{"jsonrpc":"2.0","id":11,"method":"resources/list"}]"#,
        r#"{"jsonrpc":"2.0","id":12,"result":{}}"#,
        r#"{"jsonrpc":"2.0","id":13,"method":"ping"}"#,
    ]
    .join("\n");
    let run = sb.run_with_input(&["mcp"], &format!("{input}\n"));
    run.ok();
    let lines: Vec<Value> = run
        .stdout
        .lines()
        .map(|l| serde_json::from_str(l).expect("every reply is JSON"))
        .collect();
    let code = |v: &Value| v["error"]["code"].as_i64();
    // Parse error, empty batch, not an object, no method, unknown method, unknown tool.
    assert_eq!(code(&lines[0]), Some(-32700));
    assert!(lines[0]["id"].is_null());
    assert_eq!(code(&lines[1]), Some(-32600));
    assert_eq!(code(&lines[2]), Some(-32600));
    assert_eq!(
        (code(&lines[3]), &lines[3]["id"]),
        (Some(-32600), &json!(7))
    );
    assert_eq!(
        (code(&lines[4]), &lines[4]["id"]),
        (Some(-32601), &json!(8))
    );
    assert_eq!(
        (code(&lines[5]), &lines[5]["id"]),
        (Some(-32602), &json!(9))
    );
    // A batch is answered as a batch, leaving out the notification.
    let batch = lines[6].as_array().expect("a batch reply");
    assert_eq!(batch.len(), 2);
    assert_eq!(batch[0]["id"], 10);
    assert_eq!(batch[1]["result"], json!({"resources": []}));
    // A reply sent to the server is ignored, and the server keeps going.
    assert_eq!(lines[7]["id"], 13);
    assert_eq!(lines.len(), 8, "{}", run.stdout);
}

#[test]
fn tools_read_run_and_fix_through_the_server() {
    let sb = Sandbox::new("mcp-tools");
    let replies = exchange(
        &sb,
        &[
            call(1, "lenstica_status", json!({})),
            call(
                2,
                "lenstica_run",
                json!({"lenses": ["package-managers"], "offline": true}),
            ),
            call(
                3,
                "lenstica_findings",
                json!({"lens": "package-managers", "severity": "high"}),
            ),
            call(4, "lenstica_prompt", json!({"lens": "package-managers"})),
            call(5, "lenstica_run", json!({"lenses": ["no-such-lens"]})),
        ],
    );
    let status: Value = serde_json::from_str(text(reply(&replies, 1))).unwrap();
    assert_eq!(status["min_days"], 7);
    assert_eq!(status["alert_severity"], "medium");
    assert_eq!(status["need_attention"], 0, "nothing has run yet");
    let lenses = status["lenses"].as_array().unwrap();
    let pm = lenses
        .iter()
        .find(|l| l["id"] == "package-managers")
        .expect("package-managers listed");
    assert_eq!(pm["enabled"], true);
    assert!(pm["ran_at"].is_null());
    assert!(
        lenses
            .iter()
            .any(|l| l["id"] == "vulnerabilities" && l["enabled"] == false)
    );

    let ran: Value = serde_json::from_str(text(reply(&replies, 2))).unwrap();
    let fakes = Sandbox::platform_fakes().len();
    assert_eq!(ran["ran"][0]["id"], "package-managers");
    assert_eq!(ran["ran"][0]["need_attention"], fakes);

    let found: Value = serde_json::from_str(text(reply(&replies, 3))).unwrap();
    assert_eq!(found["total"], fakes);
    let first = &found["findings"][0];
    for field in [
        "lens", "key", "severity", "category", "topic", "title", "where", "fixable",
    ] {
        assert!(first.get(field).is_some(), "{field} missing: {first:#}");
    }
    assert_eq!(first["severity"], "high");

    let prompt = text(reply(&replies, 4));
    assert!(
        prompt.contains(&format!("reported {fakes} findings")),
        "{prompt}"
    );
    assert!(
        prompt.contains("lenstica check package-managers"),
        "{prompt}"
    );

    // A tool's own failure is a result marked as an error, not a protocol error.
    let failed = reply(&replies, 5);
    assert_eq!(failed["result"]["isError"], true, "{failed:#}");
    assert!(text(failed).contains("unknown lens `no-such-lens`"));

    // A second session sees what the first stored, and fixes one finding.
    let key = found["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["key"].as_str().unwrap().starts_with("bun|"))
        .expect("a bun finding")["key"]
        .clone();
    let replies = exchange(
        &sb,
        &[
            call(
                1,
                "lenstica_finding",
                json!({"lens": "package-managers", "key": key}),
            ),
            call(
                2,
                "lenstica_fix",
                json!({"lens": "package-managers", "key": key}),
            ),
            call(
                3,
                "lenstica_finding",
                json!({"lens": "package-managers", "key": key}),
            ),
            call(4, "lenstica_finding", json!({"lens": "package-managers"})),
        ],
    );
    let finding: Value = serde_json::from_str(text(reply(&replies, 1))).unwrap();
    assert_eq!(finding["key"], key);
    assert!(
        finding["brief"]
            .as_str()
            .unwrap()
            .contains("Bun has no minimum release age"),
        "{finding:#}"
    );
    assert_eq!(text(reply(&replies, 2)), "Set Bun to 604800");
    assert_eq!(sb.setting(common::Fake::Bun).as_deref(), Some("604800"));
    let gone = reply(&replies, 3);
    assert_eq!(gone["result"]["isError"], true);
    assert!(text(gone).contains("no longer reports"), "{gone:#}");
    let missing = reply(&replies, 4);
    assert_eq!(missing["result"]["isError"], true);
    assert!(text(missing).contains("`key` is required"));
}

#[test]
fn a_broken_settings_file_is_a_tool_error_not_a_crash() {
    let sb = Sandbox::new("mcp-broken");
    sb.write_config("min_days = 0\n");
    let replies = exchange(
        &sb,
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
            call(2, "lenstica_status", json!({})),
            json!({"jsonrpc": "2.0", "id": 3, "method": "ping"}),
        ],
    );
    assert_eq!(
        reply(&replies, 1)["result"]["serverInfo"]["name"],
        "lenstica"
    );
    let status = reply(&replies, 2);
    assert_eq!(status["result"]["isError"], true);
    assert!(
        text(status).contains("min_days must be between 1 and 365"),
        "{status:#}"
    );
    assert_eq!(reply(&replies, 3)["result"], json!({}));
}
