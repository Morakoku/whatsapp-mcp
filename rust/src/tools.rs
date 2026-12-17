//! tools - catálogo de herramientas MCP (espejo de la versión JS).

use serde_json::{json, Value};
use std::sync::OnceLock;

static TOOLS_CACHE: OnceLock<Vec<Value>> = OnceLock::new();

fn output_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "ok": { "type": "boolean", "description": "true si el comando terminó sin error" },
            "output": { "type": "string", "description": "salida del comando en texto plano" },
            "code": { "type": "string", "description": "código de error estable (WA_*) cuando ok=false" }
        },
        "required": ["ok", "output"]
    })
}

fn to_param() -> Value {
    json!({ "type": "string", "description": "Contacto o número, p.ej. \"@contacto\" o \"+57 300 000 0000\"" })
}

fn send_extra() -> Value {
    json!({
        "dryRun": { "type": "boolean", "description": "Si es true, escribe el texto/adjunta el archivo y lo descarta sin enviar (recomendado primero)" },
        "confirm": { "type": "boolean", "description": "Debe ser true para enviar de verdad (o usa dryRun:true)" },
        "idempotencyKey": { "type": "string", "description": "Clave opcional para no duplicar un envío si el cliente reintenta la llamada" }
    })
}

fn response_format_param() -> Value {
    json!({ "type": "string", "enum": ["concise", "detailed"], "description": "concise = solo el texto de los mensajes; detailed = texto + metadatos (remitente/hora o resumen)" })
}

fn tool(
    name: &str,
    title: &str,
    description: &str,
    schema: Value,
    read_only: bool,
    destructive: bool,
) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": schema,
        "outputSchema": output_schema(),
        "annotations": {
            "readOnlyHint": read_only,
            "destructiveHint": destructive,
            "idempotentHint": read_only,
            "openWorldHint": false
        }
    })
}

/// Catálogo de herramientas (se construye una sola vez y se reutiliza).
pub fn tools() -> &'static [Value] {
    TOOLS_CACHE.get_or_init(build_tools).as_slice()
}

fn build_tools() -> Vec<Value> {
    let no_params = json!({ "type": "object", "properties": {}, "additionalProperties": false });
    let extra = send_extra();
    let v = vec![
        tool("wa_help", "Ayuda / tutorial", "Devuelve el saludo, las capacidades y el tutorial de uso de este servidor WhatsApp MCP.", no_params.clone(), true, false),
        tool("wa_metrics", "Métricas de uso", "Contadores de uso por herramienta, errores por código WA_* y percentiles de duración (p50/p95) del ring buffer en audit/wa-metrics.json. Solo lectura.", no_params.clone(), true, false),
        tool("wa_status", "Estado del asistente", "Reporta el estado de la app de WhatsApp (ventana/proceso) y del navegador conectado. Útil para diagnosticar antes de operar.", no_params.clone(), true, false),
        tool("wa_open_app", "Abrir WhatsApp", "Abre la app de WhatsApp de escritorio si no está abierta. Úsala antes de cualquier otra herramienta si la app podría estar cerrada.", no_params.clone(), false, false),
        tool("wa_list_chats", "Listar chats", "Lista los chats de WhatsApp (nombre, último mensaje y hora). Solo lectura; admite paginación con limit/offset o cursor (nextCursor en structuredContent).",
            json!({ "type": "object", "properties": {
                "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Máximo de chats a devolver (default 40)" },
                "offset": { "type": "integer", "minimum": 0, "description": "Cuántos chats saltar (default 0)" },
                "cursor": { "type": "string", "description": "Cursor opaco devuelto como nextCursor en la respuesta anterior (tiene prioridad sobre offset)" }
            }, "additionalProperties": false }), true, false),
        tool("wa_search_chats", "Buscar chats", "Filtra la lista de chats por texto (nombre, número o contenido) y devuelve las coincidencias. Solo lectura.",
            json!({ "type": "object", "properties": { "to": to_param() }, "required": ["to"], "additionalProperties": false }), true, false),
        tool("wa_open_chat", "Abrir chat", "Abre el chat de un contacto o número en WhatsApp y verifica que sea el destinatario correcto.",
            json!({ "type": "object", "properties": { "to": to_param() }, "required": ["to"], "additionalProperties": false }), false, false),
        tool("wa_read_chat", "Leer chat", "Abre un chat y devuelve sus últimos mensajes visibles con hora y estado de entrega. Solo lectura. response_format: concise (solo texto, default) o detailed (texto + metadatos).",
            json!({ "type": "object", "properties": {
                "to": to_param(),
                "last": { "type": "integer", "minimum": 1, "maximum": 50, "description": "Cuántos mensajes devolver (default 12, máximo 50)" },
                "response_format": response_format_param()
            }, "required": ["to"], "additionalProperties": false }), true, false),
        tool("wa_send_text", "Enviar mensaje", "Envía un mensaje de texto en un chat de WhatsApp. Acción real e irreversible: primero dryRun:true para revisar; para enviar pasa confirm:true.",
            json!({ "type": "object", "properties": {
                "to": to_param(), "text": { "type": "string", "description": "Texto a enviar" },
                "dryRun": extra["dryRun"].clone(), "confirm": extra["confirm"].clone(), "idempotencyKey": extra["idempotencyKey"].clone()
            }, "required": ["to", "text"], "additionalProperties": false }), false, true),
        tool("wa_send_file", "Enviar archivo", "Envía un archivo (PDF, imagen, etc.) con pie de mensaje opcional. Acción real e irreversible: dryRun primero; para enviar pasa confirm:true.",
            json!({ "type": "object", "properties": {
                "to": to_param(), "path": { "type": "string", "description": "Ruta absoluta del archivo en este PC" },
                "caption": { "type": "string", "description": "Pie de mensaje opcional" },
                "dryRun": extra["dryRun"].clone(), "confirm": extra["confirm"].clone(), "idempotencyKey": extra["idempotencyKey"].clone()
            }, "required": ["to", "path"], "additionalProperties": false }), false, true),
        tool("waweb_open", "Abrir pestaña de WhatsApp Web", "Asegura una pestaña propia de WhatsApp Web en Edge (misma sesión, sin QR) y la deja abierta. Úsala antes de las demás waweb_*.", no_params.clone(), false, false),
        tool("waweb_list_chats", "Listar chats (navegador)", "Lista chats recientes leyendo la base local de WhatsApp Web en la pestaña (funciona en segundo plano). Solo lectura.", no_params.clone(), true, false),
        tool("waweb_read_chat", "Leer chat (navegador)", "Abre un chat en la pestaña de WhatsApp Web y devuelve sus últimos mensajes renderizados. Funciona en segundo plano. Solo lectura. response_format: detailed (JSON con remitente/hora, default) o concise (solo texto).",
            json!({ "type": "object", "properties": {
                "to": to_param(),
                "last": { "type": "integer", "minimum": 1, "maximum": 50, "description": "Cuántos mensajes devolver (default 12, máximo 50)" },
                "response_format": response_format_param()
            }, "required": ["to"], "additionalProperties": false }), true, false),
        tool("waweb_send_text", "Enviar mensaje (navegador)", "Envía un mensaje desde la pestaña de WhatsApp Web en segundo plano (no roba el foco). dryRun primero; confirm:true para enviar.",
            json!({ "type": "object", "properties": {
                "to": to_param(), "text": { "type": "string", "description": "Texto a enviar" },
                "dryRun": extra["dryRun"].clone(), "confirm": extra["confirm"].clone(), "idempotencyKey": extra["idempotencyKey"].clone()
            }, "required": ["to", "text"], "additionalProperties": false }), false, true),
        tool("wa_campaign_plan", "Planificar campaña de reactivación", "Planifica una campaña SOLO para clientes que ya escribieron antes (los números sin historial entrante se rechazan: sería spam). Aplica opt-out, cooldown, límite diario y horario; personaliza el copy ({nombre}, {tema}, {dias}) y devuelve la cola con horarios y pausas humanas. NO envía nada.",
            json!({ "type": "object", "properties": {
                "clients": { "type": "array", "description": "Clientes a reactivar (solo los que ya escribieron)", "items": { "type": "object" } },
                "template": { "type": "string", "description": "Plantilla del mensaje con {nombre}, {tema}, {dias}" },
                "variants": { "type": "array", "items": { "type": "string" }, "description": "Variantes de plantilla para alternar (anti-bot)" },
                "cooldownDays": { "type": "integer", "minimum": 0, "description": "Días mínimos desde el último mensaje al contacto (default 30)" },
                "maxPerDay": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Máximo de mensajes hoy (default 20)" },
                "minGapSeconds": { "type": "integer", "minimum": 10, "description": "Pausa mínima entre mensajes (default 40)" },
                "maxGapSeconds": { "type": "integer", "minimum": 10, "description": "Pausa máxima entre mensajes (default 180)" },
                "quietHours": { "type": "object", "properties": {
                    "enabled": { "type": "boolean" }, "start": { "type": "integer" }, "end": { "type": "integer" }
                }, "additionalProperties": false }
            }, "required": ["clients"], "additionalProperties": false }), true, false),
    ];
    v
}

pub fn prompt_defs() -> Vec<Value> {
    vec![
        json!({
            "name": "resumir_chat",
            "description": "Resume los últimos mensajes de un chat de WhatsApp.",
            "arguments": [
                { "name": "to", "description": "Contacto o número", "required": true },
                { "name": "last", "description": "Cuántos mensajes (default 20)", "required": false }
            ]
        }),
        json!({
            "name": "borrador_respuesta",
            "description": "Lee un chat y prepara un borrador de respuesta (sin enviarlo).",
            "arguments": [
                { "name": "to", "description": "Contacto o número", "required": true },
                { "name": "tono", "description": "Tono deseado (formal, cercano...)", "required": false }
            ]
        }),
        json!({
            "name": "reactivar_clientes",
            "description": "Planifica un mensaje de reactivación SOLO para clientes que ya escribieron antes (nada de números nuevos), con cooldown y copy personalizado.",
            "arguments": [
                { "name": "clientes", "description": "Lista de clientes (nombre y último tema) en texto o CSV", "required": false }
            ]
        }),
    ]
}
