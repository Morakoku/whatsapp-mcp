// Pruebas de integración del servidor MCP en Rust (JSON-RPC por stdio, sin UI)
use std::io::Write;
use std::process::{Command, Stdio};

use proptest::prelude::*;
use serde_json::Value;

fn run_with_env(lines: &[&str], envs: &[(&str, &str)]) -> Vec<Value> {
    let bin = env!("CARGO_BIN_EXE_whatsapp-mcp");
    let mut cmd = Command::new(bin);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().expect("spawn del servidor");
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

fn run(lines: &[&str]) -> Vec<Value> {
    run_with_env(lines, &[])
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
fn initialize_declara_logging_y_experimental() {
    let out = run(&[INIT]);
    let caps = &out[0]["result"]["capabilities"];
    assert!(caps["logging"].is_object(), "debe declarar logging");
    assert!(
        caps["experimental"]["metrics"].is_object(),
        "debe marcar metrics como experimental"
    );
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
        "wa_reply",
        "wa_health",
        "wa_copy_generate",
        "waweb_send_text",
        "waweb_status",
        "wa_campaign_plan",
        "wa_metrics",
    ] {
        assert!(names.contains(&n), "falta {n}");
    }
    for t in tools {
        assert!(t["inputSchema"].is_object());
        assert!(t["annotations"].is_object());
    }
}

#[test]
fn wa_copy_generate_responde_variantes_limpias() {
    let call = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"wa_copy_generate","arguments":{"objetivo":"reactivar","nombre":"Ana","tema":"el pedido","n":2,"maxChars":160}}}"#;
    let out = run(&[INIT, call]);
    let res = out.iter().find(|v| v["id"] == 2).expect("respuesta");
    assert_eq!(res["result"]["isError"], false, "{}", res);
    let text = res["result"]["content"][0]["text"].as_str().unwrap();
    let v: Value = serde_json::from_str(text).unwrap();
    assert_eq!(v["variants"].as_array().unwrap().len(), 2);
    for variant in v["variants"].as_array().unwrap() {
        assert_eq!(variant["check"]["ok"], true, "{variant}");
        assert!(variant["chars"].as_u64().unwrap() <= 160);
    }
    assert_eq!(res["result"]["structuredContent"]["ok"], true);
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

#[test]
fn lote_json_rpc_responde_array_y_omite_notificaciones() {
    let batch = r#"[{"jsonrpc":"2.0","id":10,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/initialized"},{"jsonrpc":"2.0","id":11,"method":"prompts/list"}]"#;
    let out = run(&[INIT, batch]);
    let arr = out[1].as_array().expect("respuesta en lote");
    assert_eq!(arr.len(), 2, "la notificación no debe responder");
    assert_eq!(arr[0]["id"], 10);
    assert_eq!(arr[1]["id"], 11);
}

#[test]
fn lote_vacio_y_elementos_invalidos() {
    let out = run(&["[]", r#"[42, {"jsonrpc":"2.0","id":5,"method":"ping"}]"#]);
    assert_eq!(out[0]["error"]["code"], -32600);
    let arr = out[1].as_array().expect("array de respuestas");
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["error"]["code"], -32600);
    assert!(arr[0]["id"].is_null());
    assert_eq!(arr[1]["id"], 5);
}

#[test]
fn error_de_herramienta_emite_notificacion_de_log() {
    let out = run(&[
        INIT,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"wa_send_text","arguments":{}}}"#,
    ]);
    let log = out
        .iter()
        .find(|v| v["method"] == "notifications/message")
        .expect("notificación de log");
    assert_eq!(log["params"]["level"], "error");
    assert_eq!(log["params"]["data"]["tool"], "wa_send_text");
    let res = out.iter().find(|v| v["id"] == 2).expect("respuesta");
    assert_eq!(res["result"]["isError"], true);
}

#[test]
fn progress_token_emite_notificaciones() {
    let out = run(&[
        INIT,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"wa_help","arguments":{},"_meta":{"progressToken":"p1"}}}"#,
    ]);
    let progress: Vec<&Value> = out
        .iter()
        .filter(|v| v["method"] == "notifications/progress")
        .collect();
    assert!(progress.len() >= 2, "inicio y fin");
    assert_eq!(progress[0]["params"]["progressToken"], "p1");
    assert_eq!(progress[0]["params"]["progress"], 0);
    assert_eq!(progress[1]["params"]["progress"], 1);
    let res = out.iter().find(|v| v["id"] == 2).expect("respuesta");
    assert_eq!(res["result"]["isError"], false);
}

const FINAL_PING: &str = r#"{"jsonrpc":"2.0","id":"final-check","method":"ping"}"#;

/// Raíz temporal sin wa.ps1: cualquier herramienta real falla rápido y sin efectos.
fn fuzz_root() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join("wa-mcp-fuzz-root");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn run_fuzz(line: &str) -> Vec<Value> {
    let root = fuzz_root();
    run_with_env(
        &[line, FINAL_PING],
        &[
            ("WA_ROOT", root.to_str().unwrap()),
            // Sin CLI de navegador: una herramienta waweb_* aleatoria falla rápido y sin efectos.
            ("BROWSE_BIN", "C:\\__no_existe__\\browse.exe"),
        ],
    )
}

fn arb_json() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        any::<bool>().prop_map(Value::Bool),
        any::<i64>().prop_map(|n| serde_json::json!(n)),
        ".{0,20}".prop_map(Value::String),
        Just(Value::Null),
    ];
    leaf.prop_recursive(2, 16, 3, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::Array),
            prop::collection::hash_map("[a-zA-Z_]{0,8}", inner, 0..4)
                .prop_map(|m| Value::Object(m.into_iter().collect())),
        ]
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    // #64/#65: líneas arbitrarias (JSON inválido, Unicode raro...) no deben matar al servidor.
    #[test]
    fn lineas_aleatorias_no_matan_al_servidor(line in any::<String>()) {
        let out = run_fuzz(&line);
        prop_assert!(
            out.iter().any(|v| v["id"] == "final-check"),
            "el servidor debe seguir respondiendo después de la línea fuzz"
        );
    }

    // #64/#65: lotes JSON-RPC aleatorios (incluidos vacíos o con basura) tampoco.
    #[test]
    fn lotes_aleatorios_no_matan_al_servidor(items in prop::collection::vec(arb_json(), 0..4)) {
        let batch = Value::Array(items).to_string();
        let out = run_fuzz(&batch);
        prop_assert!(
            out.iter().any(|v| v["id"] == "final-check"),
            "el servidor debe seguir respondiendo después del lote fuzz"
        );
    }
}
