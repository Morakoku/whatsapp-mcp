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

/// Serializa todas las escrituras a stdout: el framing MCP es por líneas y no
/// puede intercalarse entre hilos.
static OUT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn emit(v: Value) {
    let _guard = OUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = io::stdout();
    let _ = writeln!(out, "{}", v);
    let _ = out.flush();
}

fn respond(id: Option<Value>, result: Value) {
    emit(json!({ "jsonrpc": "2.0", "id": id.unwrap_or(Value::Null), "result": result }));
}

fn fail(id: Option<Value>, code: i64, message: &str) {
    emit(
        json!({ "jsonrpc": "2.0", "id": id.unwrap_or(Value::Null), "error": { "code": code, "message": message } }),
    );
}

fn doc_base() -> PathBuf {
    crate::config::root_dir()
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

/// Documentos publicados: (uri, nombre, ruta, mime).
pub fn doc_pairs() -> Vec<(String, String, PathBuf, String)> {
    let root = doc_base();
    let mut out = Vec::new();
    for f in [
        "README.md",
        "CONTRIBUTING.md",
        "RESEARCH-WHATSAPP-WEB.md",
        "AUDIT-MCP-BEST-PRACTICES.md",
        "LICENSE",
    ] {
        let p = root.join(f);
        if p.exists() {
            let mime = if f == "LICENSE" {
                "text/plain"
            } else {
                "text/markdown"
            };
            out.push((file_uri(&p), f.to_string(), p, mime.to_string()));
        }
    }
    if let Ok(rd) = std::fs::read_dir(root.join("docs")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("md") {
                out.push((
                    file_uri(&p),
                    format!("docs/{}", e.file_name().to_string_lossy()),
                    p,
                    "text/markdown".to_string(),
                ));
            }
        }
    }
    out
}

pub fn resources_list() -> Vec<Value> {
    doc_pairs()
        .into_iter()
        .map(|(uri, name, _, mime)| json!({ "uri": uri, "name": name, "mimeType": mime }))
        .collect()
}

fn prompt_messages(name: &str, args: &Value) -> Option<Vec<Value>> {
    let to = args
        .get("to")
        .and_then(|v| v.as_str())
        .unwrap_or("<contacto>");
    let text = match name {
        "resumir_chat" => {
            let last = args
                .get("last")
                .and_then(|v| v.as_i64())
                .unwrap_or(20)
                .clamp(1, 50);
            format!(
                "Lee el chat de {} con wa_read_chat (to: {:?}, last: {}) y hazme un resumen: quién escribió, qué piden, pendientes y fecha de lo último. No envíes nada.",
                to, to, last
            )
        }
        "borrador_respuesta" => {
            let tono = args
                .get("tono")
                .and_then(|v| v.as_str())
                .unwrap_or("cercano y profesional");
            format!(
                "Lee el chat de {} con wa_read_chat, redacta un borrador de respuesta en tono {} y muéstramelo. NO lo envíes; si quiero enviarlo te lo pediré después con wa_send_text (dryRun primero).",
                to, tono
            )
        }
        "reactivar_clientes" => {
            let clientes = args
                .get("clientes")
                .and_then(|v| v.as_str())
                .unwrap_or("<pega aquí tu lista de clientes con nombre y último tema>");
            format!(
                "Diseña un mensaje de reactivación personalizado por cliente SOLO para clientes que ya han escrito antes (nada de números nuevos: sería spam). Reglas: copy personalizado con nombre y último tema, tono humano, un solo mensaje corto, sin enlaces innecesarios, horario laboral, cooldown entre mensajes y máximo 1 por cliente. Clientes: {}. Entrégame: mensaje por cliente + orden de envío con esperas. NO envíes nada todavía.",
                clientes
            )
        }
        _ => return None,
    };
    Some(vec![
        json!({ "role": "user", "content": { "type": "text", "text": text } }),
    ])
}

fn _unused() {}

pub fn serve() {
    let ctx = Arc::new(dispatch::Ctx::new(config::load()));
    let pending = Arc::new(AtomicUsize::new(0));
    let stdin = io::stdin();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => continue,
        };
        if line.trim().is_empty() {
            continue;
        }
        if line.len() > 8 * 1024 * 1024 {
            fail(None, -32600, "Petición demasiado grande");
            continue;
        }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => {
                fail(None, -32700, "JSON inválido");
                continue;
            }
        };
        if !msg.is_object() {
            fail(None, -32600, "Petición inválida");
            continue;
        }
        let id = msg.get("id").cloned();
        let method = match msg.get("method").and_then(|m| m.as_str()) {
            Some(m) => m.to_string(),
            None => {
                if id.is_some() {
                    fail(id, -32600, "Petición inválida: falta \"method\"");
                }
                continue;
            }
        };
        let params = msg.get("params").cloned().unwrap_or(Value::Null);

        match method.as_str() {
            "initialize" => {
                let requested = params
                    .get("protocolVersion")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let version = if PROTOCOLS.contains(&requested) {
                    requested
                } else {
                    "2025-06-18"
                };
                respond(
                    id,
                    json!({
                        "protocolVersion": version,
                        "capabilities": {
                            "tools": { "listChanged": false },
                            "resources": { "listChanged": false, "subscribe": false },
                            "prompts": { "listChanged": false }
                        },
                        "serverInfo": { "name": SERVER_NAME, "version": VERSION },
                        "instructions": instructions()
                    }),
                );
            }
            "notifications/initialized" | "initialized" => {}
            "notifications/cancelled" => {
                if let Some(rid) = params.get("requestId") {
                    dispatch::cancel_request(&ctx, &dispatch::id_key(rid));
                }
            }
            "ping" => respond(id, json!({})),
            "tools/list" => respond(id, json!({ "tools": tools::tools() })),
            "resources/list" => respond(id, json!({ "resources": resources_list() })),
            "resources/read" => {
                let uri = params.get("uri").and_then(|v| v.as_str()).unwrap_or("");
                // Solo se sirven documentos publicados; la ruta sale de la lista, no del URI del cliente.
                let known = doc_pairs().into_iter().find(|(u, ..)| u == uri);
                match known {
                    None => fail(id, -32602, &format!("Recurso no disponible: {}", uri)),
                    Some((_, _, path, mime)) => match std::fs::read_to_string(&path) {
                        Ok(text) => respond(
                            id,
                            json!({ "contents": [{ "uri": uri, "mimeType": mime, "text": text }] }),
                        ),
                        Err(_) => fail(id, -32603, &format!("No se pudo leer el recurso: {}", uri)),
                    },
                }
            }
            "prompts/list" => respond(id, json!({ "prompts": tools::prompt_defs() })),
            "prompts/get" => {
                let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                match prompt_messages(name, &args) {
                    Some(messages) => {
                        let desc = tools::prompt_defs()
                            .into_iter()
                            .find(|p| p["name"].as_str() == Some(name))
                            .and_then(|p| p["description"].as_str().map(str::to_string))
                            .unwrap_or_default();
                        respond(id, json!({ "description": desc, "messages": messages }))
                    }
                    None => fail(id, -32602, &format!("Prompt desconocido: {}", name)),
                }
            }
            "tools/call" => {
                let name = params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let known = tools::tools()
                    .iter()
                    .any(|t| t["name"].as_str() == Some(name.as_str()));
                if !known {
                    fail(id, -32602, &format!("Herramienta desconocida: {}", name));
                } else {
                    let ctx2 = ctx.clone();
                    let key = id.as_ref().map(dispatch::id_key).unwrap_or_default();
                    let pending2 = pending.clone();
                    let id2 = id.clone();
                    let is_notification = id.is_none();
                    pending.fetch_add(1, Ordering::SeqCst);
                    std::thread::spawn(move || {
                        // Acota la concurrencia (cada petición puede lanzar subprocesos).
                        let _permit = ctx2.sem.acquire();
                        // Guard RAII: el contador se decrementa aunque haya panic.
                        struct PendingGuard(Arc<AtomicUsize>);
                        impl Drop for PendingGuard {
                            fn drop(&mut self) {
                                self.0.fetch_sub(1, Ordering::SeqCst);
                            }
                        }
                        let _pg = PendingGuard(pending2);

                        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            dispatch::dispatch(&ctx2, &name, &args, &key)
                        }));
                        if is_notification || dispatch::was_cancelled(&ctx2, &key) {
                            return; // notificación o cancelada: no se responde
                        }
                        let res = match result {
                            Ok(r) => r,
                            Err(_) => dispatch::ToolOut::err(
                                "Error interno: la herramienta falló inesperadamente (panic).",
                            ),
                        };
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
                    });
                }
            }
            other => {
                if id.is_some() {
                    fail(id, -32601, &format!("Método no soportado: {}", other));
                }
            }
        }
    }
    // stdin cerrado: esperar a que terminen las peticiones en vuelo
    while pending.load(Ordering::SeqCst) > 0 {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
