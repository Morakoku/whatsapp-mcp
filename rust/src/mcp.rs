//! mcp - servidor MCP por stdio (JSON-RPC por líneas) en Rust.

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};

use crate::{config, dispatch, tools};

pub const PROTOCOLS: [&str; 3] = ["2024-11-05", "2025-03-26", "2025-06-18"];
pub const SERVER_NAME: &str = "whatsapp-mcp";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn instructions() -> String {
    "¡Hola! Soy whatsapp-mcp (motor Rust), tu asistente de WhatsApp en este PC (cuenta ya vinculada, sin QR). \
     Dos canales: (1) app de escritorio: wa_open_app, wa_list_chats, wa_search_chats, wa_open_chat, wa_read_chat, wa_send_text, wa_send_file; \
     (2) navegador en segundo plano: waweb_open, waweb_list_chats, waweb_read_chat, waweb_send_text. \
     También wa_status, wa_help y wa_campaign_plan (planifica campañas SOLO para clientes que ya escribieron; no envía nada). \
     Tutorial: prepara el canal → oriéntate con wa_list_chats → lee con wa_read_chat → envía con dryRun:true y luego confirm:true."
        .to_string()
}

fn respond(out: &mut impl Write, id: Option<Value>, result: Value) {
    let _ = writeln!(out, "{}", json!({ "jsonrpc": "2.0", "id": id.unwrap_or(Value::Null), "result": result }));
    let _ = out.flush();
}

/// Escribe una respuesta desde cualquier hilo (los envíos corren en paralelo).
fn emit(v: Value) {
    let mut out = io::stdout();
    let _ = writeln!(out, "{}", v);
    let _ = out.flush();
}

fn fail(out: &mut impl Write, id: Option<Value>, code: i64, message: &str) {
    let _ = writeln!(out, "{}", json!({ "jsonrpc": "2.0", "id": id.unwrap_or(Value::Null), "error": { "code": code, "message": message } }));
    let _ = out.flush();
}

fn doc_base() -> PathBuf {
    std::env::current_dir().unwrap_or_default()
}

fn file_uri(p: &std::path::Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let mut uri = String::from("file:///");
    for ch in s.chars() {
        match ch {
            ' ' => uri.push_str("%20"),
            '#' => uri.push_str("%23"),
            '?' => uri.push_str("%3F"),
            other => uri.push(other),
        }
    }
    uri
}

fn uri_to_path(uri: &str) -> PathBuf {
    let raw = uri.strip_prefix("file:///").unwrap_or(uri);
    let mut decoded = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '%' {
            let hex: String = chars.by_ref().take(2).collect();
            if let Ok(b) = u8::from_str_radix(&hex, 16) {
                decoded.push(b as char);
                continue;
            }
            decoded.push('%');
            decoded.push_str(&hex);
        } else {
            decoded.push(c);
        }
    }
    #[cfg(windows)]
    {
        PathBuf::from(decoded.replace('/', "\\"))
    }
    #[cfg(not(windows))]
    {
        PathBuf::from(decoded)
    }
}

pub fn resources_list() -> Vec<Value> {
    let root = doc_base();
    let mut out = Vec::new();
    for f in ["README.md", "CONTRIBUTING.md", "RESEARCH-WHATSAPP-WEB.md", "AUDIT-MCP-BEST-PRACTICES.md", "LICENSE"] {
        let p = root.join(f);
        if p.exists() {
            let mime = if f == "LICENSE" { "text/plain" } else { "text/markdown" };
            out.push(json!({ "uri": file_uri(&p), "name": f, "mimeType": mime }));
        }
    }
    if let Ok(rd) = std::fs::read_dir(root.join("docs")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("md") {
                out.push(json!({
                    "uri": file_uri(&p),
                    "name": format!("docs/{}", e.file_name().to_string_lossy()),
                    "mimeType": "text/markdown"
                }));
            }
        }
    }
    out
}

fn prompt_messages(name: &str, args: &Value) -> Option<Vec<Value>> {
    let to = args.get("to").and_then(|v| v.as_str()).unwrap_or("<contacto>");
    let text = match name {
        "resumir_chat" => {
            let last = args.get("last").and_then(|v| v.as_i64()).unwrap_or(20).clamp(1, 50);
            format!(
                "Lee el chat de {} con wa_read_chat (to: {:?}, last: {}) y hazme un resumen: quién escribió, qué piden, pendientes y fecha de lo último. No envíes nada.",
                to, to, last
            )
        }
        "borrador_respuesta" => {
            let tono = args.get("tono").and_then(|v| v.as_str()).unwrap_or("cercano y profesional");
            format!(
                "Lee el chat de {} con wa_read_chat, redacta un borrador de respuesta en tono {} y muéstramelo. NO lo envíes; si quiero enviarlo te lo pediré después con wa_send_text (dryRun primero).",
                to, tono
            )
        }
        "reactivar_clientes" => {
            let clientes = args.get("clientes").and_then(|v| v.as_str()).unwrap_or("<pega aquí tu lista de clientes con nombre y último tema>");
            format!(
                "Diseña un mensaje de reactivación personalizado por cliente SOLO para clientes que ya han escrito antes (nada de números nuevos: sería spam). Reglas: copy personalizado con nombre y último tema, tono humano, un solo mensaje corto, sin enlaces innecesarios, horario laboral, cooldown entre mensajes y máximo 1 por cliente. Clientes: {}. Entrégame: mensaje por cliente + orden de envío con esperas. NO envíes nada todavía.",
                clientes
            )
        }
        _ => return None,
    };
    Some(vec![json!({ "role": "user", "content": { "type": "text", "text": text } })])
}

fn _unused() {}

pub fn serve() {
    let ctx = Arc::new(dispatch::Ctx::new(config::load()));
    let pending = Arc::new(AtomicUsize::new(0));
    let stdin = io::stdin();
    let mut out = io::stdout();
    for line in stdin.lock().lines() {
        let line = match line { Ok(l) => l, Err(_) => break };
        if line.trim().is_empty() { continue; }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => { fail(&mut out, None, -32700, "JSON inválido"); continue; }
        };
        if !msg.is_object() { fail(&mut out, None, -32600, "Petición inválida"); continue; }
        let id = msg.get("id").cloned();
        let method = match msg.get("method").and_then(|m| m.as_str()) {
            Some(m) => m.to_string(),
            None => {
                if id.is_some() { fail(&mut out, id, -32600, "Petición inválida: falta \"method\""); }
                continue;
            }
        };
        let params = msg.get("params").cloned().unwrap_or(Value::Null);

        match method.as_str() {
            "initialize" => {
                let requested = params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or("");
                let version = if PROTOCOLS.contains(&requested) { requested } else { "2025-06-18" };
                respond(&mut out, id, json!({
                    "protocolVersion": version,
                    "capabilities": {
                        "tools": { "listChanged": false },
                        "resources": { "listChanged": false, "subscribe": false },
                        "prompts": { "listChanged": false }
                    },
                    "serverInfo": { "name": SERVER_NAME, "version": VERSION },
                    "instructions": instructions()
                }));
            }
            "notifications/initialized" | "initialized" => {}
            "notifications/cancelled" => {
                if let Some(rid) = params.get("requestId") {
                    dispatch::cancel_request(&ctx, &dispatch::id_key(rid));
                }
            }
            "ping" => respond(&mut out, id, json!({})),
            "tools/list" => respond(&mut out, id, json!({ "tools": tools::tools() })),
            "resources/list" => respond(&mut out, id, json!({ "resources": resources_list() })),
            "resources/read" => {
                let uri = params.get("uri").and_then(|v| v.as_str()).unwrap_or("");
                let known = resources_list().into_iter().find(|r| r["uri"].as_str() == Some(uri));
                match known {
                    None => fail(&mut out, id, -32602, &format!("Recurso no disponible: {}", uri)),
                    Some(r) => match std::fs::read_to_string(uri_to_path(uri)) {
                        Ok(text) => respond(&mut out, id, json!({ "contents": [{ "uri": uri, "mimeType": r["mimeType"], "text": text }] })),
                        Err(_) => fail(&mut out, id, -32603, &format!("No se pudo leer el recurso: {}", uri)),
                    },
                }
            }
            "prompts/list" => respond(&mut out, id, json!({ "prompts": tools::prompt_defs() })),
            "prompts/get" => {
                let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                match prompt_messages(name, &args) {
                    Some(messages) => respond(&mut out, id, json!({ "messages": messages })),
                    None => fail(&mut out, id, -32602, &format!("Prompt desconocido: {}", name)),
                }
            }
            "tools/call" => {
                let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let known = tools::tools().iter().any(|t| t["name"].as_str() == Some(name.as_str()));
                if !known {
                    fail(&mut out, id, -32602, &format!("Herramienta desconocida: {}", name));
                } else {
                    let ctx2 = ctx.clone();
                    let key = id.as_ref().map(dispatch::id_key).unwrap_or_default();
                    let pending2 = pending.clone();
                    let id2 = id.clone();
                    pending.fetch_add(1, Ordering::SeqCst);
                    std::thread::spawn(move || {
                        let res = dispatch::dispatch(&ctx2, &name, &args, &key);
                        let mut sc = json!({ "ok": !res.is_error, "output": res.text });
                        if let Some(c) = &res.code {
                            sc["code"] = json!(c);
                        }
                        emit(json!({
                            "jsonrpc": "2.0",
                            "id": id2.unwrap_or(Value::Null),
                            "result": {
                                "content": [{ "type": "text", "text": res.text }],
                                "structuredContent": sc,
                                "isError": res.is_error
                            }
                        }));
                        pending2.fetch_sub(1, Ordering::SeqCst);
                    });
                }
            }
            other => {
                if id.is_some() { fail(&mut out, id, -32601, &format!("Método no soportado: {}", other)); }
            }
        }
    }
    // stdin cerrado: esperar a que terminen las peticiones en vuelo
    while pending.load(Ordering::SeqCst) > 0 {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
