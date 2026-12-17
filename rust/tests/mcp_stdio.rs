// Pruebas de integración del servidor MCP en Rust (JSON-RPC por stdio, sin UI)
use std::io::Write;
use std::process::{Command, Stdio};

fn run(lines: &[&str]) -> Vec<serde_json::Value> {
    let bin = env!("CARGO_BIN_EXE_whatsapp-mcp");
    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn del servidor");
    {
        let stdin = child.stdin.as_mut().expect("stdin");
        for l in lines {
            writeln!(stdin, "{}", l).expect("escribir");
        }
    }
    let out = child.wait_with_output().expect("esperar");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("respuesta JSON"))
        .collect()
}

const INIT: &str =
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#;

#[test]
fn initialize_responde_serverinfo_y_capacidades() {
    let out = run(&[INIT]);
    let r = &out[0]["result"];
    assert_eq!(r["serverInfo"]["name"], "whatsapp-mcp");
    assert_eq!(r["protocolVersion"], "2024-11-05");
    assert!(r["capabilities"]["tools"].is_object());
    assert!(r["capabilities"]["resources"].is_object());
    assert!(r["capabilities"]["prompts"].is_object());
}

#[test]
fn version_no_soportada_se_negocia() {
    let line =
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"1.0.0"}}"#;
    let out = run(&[line]);
    assert_eq!(out[0]["result"]["protocolVersion"], "2025-06-18");
}

#[test]
fn tools_list_tiene_las_principales() {
    let out = run(&[INIT, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#]);
    let tools = out[1]["result"]["tools"].as_array().expect("tools");
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    for n in [
        "wa_help",
        "wa_status",
        "wa_list_chats",
        "wa_send_text",
        "waweb_send_text",
        "wa_campaign_plan",
    ] {
        assert!(names.contains(&n), "falta {n}");
    }
    for t in tools {
        assert!(t["inputSchema"].is_object());
        assert!(t["annotations"].is_object());
    }
}

#[test]
fn errores_de_protocolo() {
    let out = run(&[
        INIT,
        r#"{"jsonrpc":"2.0","id":2,"method":"no/existe"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"no_existe","arguments":{}}}"#,
    ]);
    assert_eq!(out[1]["error"]["code"], -32601);
    assert_eq!(out[2]["error"]["code"], -32602);
}

#[test]
fn json_invalido_da_parse_error() {
    let out = run(&["esto no es json"]);
    assert_eq!(out[0]["error"]["code"], -32700);
    assert!(out[0]["id"].is_null());
}

#[test]
fn resources_read_solo_sirve_documentos_publicados() {
    let out = run(&[
        INIT,
        r#"{"jsonrpc":"2.0","id":2,"method":"resources/list"}"#,
    ]);
    let resources = out[1]["result"]["resources"].as_array().expect("resources");
    let readme = resources
        .iter()
        .find(|r| r["name"] == "README.md")
        .expect("README.md en resources/list");
    let uri = readme["uri"].as_str().unwrap();

    let read_line =
        serde_json::json!({"jsonrpc":"2.0","id":2,"method":"resources/read","params":{"uri":uri}})
            .to_string();
    let bad_line = r#"{"jsonrpc":"2.0","id":3,"method":"resources/read","params":{"uri":"file:///C:/Windows/win.ini"}}"#;
    let out2 = run(&[INIT, &read_line, bad_line]);
    assert!(
        out2[1]["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .len()
            > 50
    );
    assert_eq!(out2[2]["error"]["code"], -32602);
}

#[test]
fn prompts_list_y_get() {
    let out = run(&[
        INIT,
        r#"{"jsonrpc":"2.0","id":2,"method":"prompts/list"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"prompts/get","params":{"name":"resumir_chat","arguments":{"to":"3000000000"}}}"#,
    ]);
    let names: Vec<&str> = out[1]["result"]["prompts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["name"].as_str())
        .collect();
    assert!(names.contains(&"reactivar_clientes"));
    assert_eq!(out[2]["result"]["messages"].as_array().unwrap().len(), 1);
}
