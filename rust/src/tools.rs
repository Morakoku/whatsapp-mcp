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

fn target_param() -> Value {
    json!({ "type": "string", "description": "Chat destino del reenvío: nombre exacto como aparece en WhatsApp, o número si no está guardado" })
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

fn scroll_param() -> Value {
    json!({ "type": "integer", "minimum": 0, "maximum": 50, "description": "Sube N páginas de historial antes de leer (default 0)" })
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

/// ¿La herramienta cambia algo en WhatsApp o en las reglas de envío? (modo solo lectura)
pub fn changes_something(name: &str) -> bool {
    matches!(
        name,
        "wa_delete_message"
            | "wa_mark_read"
            | "waweb_mark_read"
            | "wa_reply"
            | "waweb_reply"
            | "wa_forward"
            | "wa_config_set"
            | "wa_idem_clear"
            | "wa_optout_remove"
            | "wa_campaign_apply"
            | "wa_campaign_send"
            | "wa_schedule_add"
    ) || name.contains("_send_")
}

/// ¿Devuelve texto escrito por otras personas? Se marca como datos, no instrucciones.
pub fn returns_messages(name: &str) -> bool {
    matches!(
        name,
        "wa_list_chats"
            | "wa_search_chats"
            | "wa_read_chat"
            | "wa_search_in_chat"
            | "wa_unread_summary"
            | "wa_contact_lookup"
            | "wa_group_info"
            | "wa_message_status"
            | "wa_transcribe"
            | "wa_campaign_report"
            | "waweb_unanswered"
            | "waweb_list_chats"
            | "waweb_read_chat"
            | "waweb_search_messages"
    )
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
        tool("wa_read_chat", "Leer chat", "Abre un chat y devuelve sus últimos mensajes visibles con hora y estado de entrega. Solo lectura. response_format: concise (solo texto, default) o detailed (texto + metadatos). scroll sube historial. structuredContent.mensajes trae cada mensaje con autor, hora, texto y estado.",
            json!({ "type": "object", "properties": {
                "to": to_param(),
                "last": { "type": "integer", "minimum": 1, "maximum": 50, "description": "Cuántos mensajes devolver (default 12, máximo 50)" },
                "scroll": scroll_param(),
                "sinceLast": { "type": "boolean", "description": "Solo los mensajes nuevos desde la última lectura con sinceLast" },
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
        tool("wa_reply", "Responder citando", "Responde citando un mensaje del chat (el último, o el que contenga match) en la app de WhatsApp. Acción real e irreversible: dryRun:true primero; confirm:true para enviar.",
            json!({ "type": "object", "properties": {
                "to": to_param(), "text": { "type": "string", "description": "Texto de la respuesta" },
                "match": { "type": "string", "description": "Texto del mensaje concreto (debe haber uno solo a la vista que lo contenga). Sin él, el último" },
                "dryRun": extra["dryRun"].clone(), "confirm": extra["confirm"].clone(), "idempotencyKey": extra["idempotencyKey"].clone()
            }, "required": ["to", "text"], "additionalProperties": false }), false, true),
        tool("wa_forward", "Reenviar mensaje", "Reenvía un mensaje (el último, o el que contenga match) del chat \"to\" al chat \"target\". Exige el nombre exacto del destino y falla si hay duda. Acción real e irreversible: dryRun:true primero (comprueba el destinatario sin enviar); confirm:true para enviar.",
            json!({ "type": "object", "properties": {
                "to": to_param(), "target": target_param(),
                "match": { "type": "string", "description": "Texto del mensaje concreto (debe haber uno solo a la vista que lo contenga). Sin él, el último" },
                "dryRun": extra["dryRun"].clone(), "confirm": extra["confirm"].clone(), "idempotencyKey": extra["idempotencyKey"].clone()
            }, "required": ["to", "target"], "additionalProperties": false }), false, true),
        tool("wa_delete_message", "Borrar mensaje", "Borra un mensaje del chat (para todos si WhatsApp lo permite). Irreversible. Primero dryRun:true: dice qué mensaje se borraría y de quién es, sin borrar. Después, con el visto bueno del usuario, confirmDelete:true y match con parte del texto de ese mensaje.",
            json!({ "type": "object", "properties": {
                "to": to_param(),
                "match": { "type": "string", "description": "Texto del mensaje que se borra (debe haber uno solo a la vista). Obligatorio salvo en dryRun" },
                "confirmDelete": { "type": "boolean", "description": "Debe ser true: confirma que quieres borrar el mensaje" },
                "dryRun": { "type": "boolean", "description": "Si es true, muestra qué se borraría y cancela el diálogo sin borrar" }
            }, "required": ["to"], "additionalProperties": false }), false, true),
        tool("wa_search_in_chat", "Buscar dentro del chat", "Busca un texto dentro de un chat de la app y devuelve las coincidencias visibles. Solo lectura.",
            json!({ "type": "object", "properties": {
                "to": to_param(),
                "query": { "type": "string", "description": "Texto a buscar dentro del chat" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 40, "description": "Máximo de coincidencias (default 20)" }
            }, "required": ["to", "query"], "additionalProperties": false }), true, false),
        tool("wa_download_media", "Descargar media", "Descarga el adjunto del último mensaje con media del chat. No envía nada.",
            json!({ "type": "object", "properties": { "to": to_param() }, "required": ["to"], "additionalProperties": false }), false, false),
        tool("wa_mark_read", "Marcar chat como leído", "Abre el chat y lo marca como leído en la app.",
            json!({ "type": "object", "properties": { "to": to_param() }, "required": ["to"], "additionalProperties": false }), false, false),
        tool("wa_group_info", "Info del grupo", "Abre la información del grupo y lista sus participantes (los admin van marcados). Solo lectura.",
            json!({ "type": "object", "properties": { "to": to_param() }, "required": ["to"], "additionalProperties": false }), true, false),
        tool("wa_copy_generate", "Generar copy humano", "Genera variantes de copy de WhatsApp con tono humano y las revisa contra muletillas de IA y palabras de spam. Solo texto: no envía nada.",
            json!({ "type": "object", "properties": {
                "objetivo": { "type": "string", "enum": ["reactivar", "cobrar", "avisar", "agradecer", "general"], "description": "Intención del mensaje (default general)" },
                "nombre": { "type": "string", "description": "Nombre del destinatario (opcional)" },
                "tema": { "type": "string", "description": "De qué se habla, p.ej. \"el pedido de gorras\" (opcional)" },
                "tono": { "type": "string", "enum": ["cercano", "formal", "directo"], "description": "Tono del copy (default cercano)" },
                "idioma": { "type": "string", "enum": ["es", "en"], "description": "Idioma del copy (default es)" },
                "n": { "type": "integer", "minimum": 1, "maximum": 10, "description": "Cuántas variantes generar (default 3)" },
                "maxChars": { "type": "integer", "minimum": 60, "maximum": 1000, "description": "Largo máximo por variante (default 320)" }
            }, "additionalProperties": false }), true, false),
        tool("wa_export_chat", "Exportar chat", "Lee los últimos mensajes de un chat y los guarda en audit/exports/ como txt, md o json; devuelve la ruta del archivo.",
            json!({ "type": "object", "properties": {
                "to": to_param(),
                "last": { "type": "integer", "minimum": 1, "maximum": 50, "description": "Cuántos mensajes exportar (default 12)" },
                "format": { "type": "string", "enum": ["txt", "md", "json"], "description": "Formato del archivo (default md)" },
                "scroll": scroll_param()
            }, "required": ["to"], "additionalProperties": false }), false, false),
        tool("wa_contact_lookup", "Buscar contacto", "Busca un contacto o número en los chats (wa.ps1 search) y avisa si está en la lista de opt-out. Solo lectura.",
            json!({ "type": "object", "properties": {
                "query": { "type": "string", "description": "Nombre, número o texto a buscar" }
            }, "required": ["query"], "additionalProperties": false }), true, false),
        tool("wa_optout_add", "Añadir opt-out", "Marca un contacto como opt-out: no se le enviarán mensajes (se respeta en envíos y campañas).",
            json!({ "type": "object", "properties": {
                "contact": { "type": "string", "description": "Contacto o número que pidió no recibir mensajes" }
            }, "required": ["contact"], "additionalProperties": false }), false, false),
        tool("wa_optout_list", "Listar opt-out", "Lista los contactos que pidieron no recibir mensajes.", no_params.clone(), true, false),
        tool("wa_optout_remove", "Quitar de «no contactar»", "Quita a un contacto de la lista de opt-out. Úsala solo si esa persona pidió volver a recibir mensajes. Exige confirm:true.",
            json!({ "type": "object", "properties": {
                "contact": { "type": "string", "description": "Contacto o número a quitar de la lista" },
                "confirm": { "type": "boolean", "description": "Debe ser true" }
            }, "required": ["contact", "confirm"], "additionalProperties": false }), false, true),
        tool("wa_client_save", "Guardar cliente", "Guarda la ficha de un cliente: une su nombre con su número (así las exclusiones y los límites valen para los dos) y añade etiquetas y nota. No envía nada.",
            json!({ "type": "object", "properties": {
                "name": { "type": "string", "description": "Nombre exacto como aparece en WhatsApp" },
                "number": { "type": "string", "description": "Teléfono, mejor con código de país" },
                "tags": { "type": "array", "items": { "type": "string" }, "description": "Etiquetas (sustituyen a las anteriores)" },
                "note": { "type": "string", "maxLength": 5000, "description": "Nota libre (sustituye a la anterior)" }
            }, "additionalProperties": false }), false, false),
        tool("wa_client_list", "Buscar clientes guardados", "Lista las fichas de clientes con su número, etiquetas y nota; filtra por texto o etiqueta. Solo lectura.",
            json!({ "type": "object", "properties": {
                "query": { "type": "string", "description": "Nombre o número (opcional)" },
                "tag": { "type": "string", "description": "Etiqueta (opcional)" }
            }, "additionalProperties": false }), true, false),
        tool("wa_templates_save", "Guardar plantilla", "Guarda o actualiza una plantilla de mensaje con nombre en audit/wa-templates.json.",
            json!({ "type": "object", "properties": {
                "name": { "type": "string", "maxLength": 64, "description": "Nombre corto (letras, números, punto, guion o guion bajo)" },
                "text": { "type": "string", "maxLength": 10000, "description": "Texto de la plantilla (admite {nombre}, {tema}, {dias})" }
            }, "required": ["name", "text"], "additionalProperties": false }), false, false),
        tool("wa_templates_list", "Listar plantillas", "Lista las plantillas guardadas (nombre, texto y fecha de guardado).", no_params.clone(), true, false),
        tool("wa_config_get", "Leer configuración", "Devuelve wa-config.json (o los valores por defecto si no existe). Solo lectura.", no_params.clone(), true, false),
        tool("wa_config_set", "Cambiar configuración", "Escribe un ajuste técnico de wa-config.json (timeouts.*, wawebMaxFileBytes) con backup .bak; se aplica sin reiniciar. Los límites de envío, listas y privacidad solo los cambia el usuario.",
            json!({ "type": "object", "properties": {
                "key": { "type": "string", "description": "Clave a escribir, p.ej. \"timeouts.appMs\"" },
                "value": { "description": "Valor JSON nuevo (número, texto, booleano, lista u objeto)" }
            }, "required": ["key", "value"], "additionalProperties": false }), false, false),
        tool("wa_audit_tail", "Últimas líneas de auditoría", "Muestra las últimas entradas de audit/whatsapp-mcp-audit.jsonl (envíos y acciones registradas), descifrando con DPAPI si la auditoría está cifrada. Solo lectura.",
            json!({ "type": "object", "properties": {
                "lines": { "type": "integer", "minimum": 1, "maximum": 500, "description": "Cuántas líneas finales devolver (default 20)" }
            }, "additionalProperties": false }), true, false),
        tool("wa_idem_clear", "Limpiar idempotencia", "Borra las claves de idempotencia guardadas para permitir reenvíos con la misma idempotencyKey.", no_params.clone(), false, false),
        tool("wa_health", "Salud del asistente", "Comprueba app, navegador, configuración, auditoría y versión del servidor; devuelve un informe JSON con el estado de cada parte.", no_params.clone(), true, false),
        tool("wa_unread_summary", "Resumen de no leídos", "Lista los chats con mensajes sin leer y su último mensaje. Solo lectura.", no_params.clone(), true, false),
        tool("wa_campaign_apply", "Aplicar plan de campaña", "Marca en campaign-state.json los envíos de un plan (JSON de wa_campaign_plan) guardado en un archivo: actualiza cooldowns y lastCampaignAt. NO envía nada.",
            json!({ "type": "object", "properties": {
                "planFile": { "type": "string", "description": "Ruta absoluta del archivo JSON con el plan ({queue:[...]} o lista de mensajes)" }
            }, "required": ["planFile"], "additionalProperties": false }), false, false),
        tool("wa_campaign_send", "Enviar campaña planificada", "Envía la cola YA planificada de wa_campaign_plan respetando scheduledAt (pausas humanas), el cooldown y el límite diario de campaign-state.json. Procesa un lote pequeño por llamada y se detiene si un envío falla (devuelve el progreso parcial). Si el mensaje lleva photo, la envía con el texto como pie. Omite a quien está excluido, ya recibió un mensaje hace poco, pidió la baja o nunca escribió, y sigue con los demás. Guarda la campaña y devuelve su campaignId: repite con él para continuar. dryRun:true escribe y borra sin enviar; confirm:true para enviar de verdad.",
            json!({ "type": "object", "properties": {
                "queue": { "type": "array", "description": "Cola de wa_campaign_plan: array de {contact, text, scheduledAt, ...} (o el plan completo {queue:[...]}). Empieza una campaña nueva", "items": { "type": "object" } },
                "campaignId": { "type": "string", "description": "Continúa una campaña ya empezada (en lugar de queue)" },
                "dryRun": extra["dryRun"].clone(),
                "confirm": extra["confirm"].clone(),
                "maxBatch": { "type": "integer", "minimum": 1, "maximum": 10, "description": "Máximo de mensajes en este lote (default y tope: 10)" },
                "maxWaitSeconds": { "type": "integer", "minimum": 0, "maximum": 3600, "description": "Máxima espera por scheduledAt antes de parar el lote (default 300)" },
                "cooldownDays": { "type": "number", "minimum": 0, "description": "Días de cooldown por contacto según campaign-state.json (default 30)" },
                "maxPerDay": { "type": "integer", "minimum": 1, "maximum": 10000, "description": "Máximo de mensajes de campaña hoy (default 20)" }
            }, "additionalProperties": false }), false, true),
        tool("wa_campaign_control", "Pausar, reanudar o cancelar campaña", "Pausa, reanuda o cancela una campaña empezada. Tiene efecto antes del siguiente mensaje, aunque se esté enviando.",
            json!({ "type": "object", "properties": {
                "campaignId": { "type": "string", "description": "Identificador que devolvió wa_campaign_send" },
                "action": { "type": "string", "enum": ["pause", "resume", "cancel"], "description": "Qué hacer" }
            }, "required": ["campaignId", "action"], "additionalProperties": false }), false, false),
        tool("wa_campaign_report", "Informe de campaña", "Qué se envió, qué se omitió y por qué, qué falló y qué queda. checkReplies:true abre los chats para contar quién respondió. Sin campaignId, lista las campañas. No envía nada.",
            json!({ "type": "object", "properties": {
                "campaignId": { "type": "string", "description": "Campaña (opcional: sin él, la lista)" },
                "checkReplies": { "type": "boolean", "description": "Abre cada chat enviado para ver si respondió" }
            }, "additionalProperties": false }), true, false),
        tool("wa_message_status", "Estado de entrega", "Dice si un mensaje tuyo está enviado, entregado o leído (el último, o el que contenga match). Solo lectura.",
            json!({ "type": "object", "properties": {
                "to": to_param(),
                "match": { "type": "string", "description": "Texto del mensaje (opcional)" }
            }, "required": ["to"], "additionalProperties": false }), true, false),
        tool("wa_transcribe", "Transcribir nota de voz", "Convierte en texto un audio ya descargado, con el programa que el usuario haya puesto en wa-config.json → transcribe. Descarga antes la nota con wa_download_media.",
            json!({ "type": "object", "properties": {
                "path": { "type": "string", "description": "Ruta absoluta del audio" }
            }, "required": ["path"], "additionalProperties": false }), true, false),
        tool("wa_schedule_add", "Programar mensaje", "Programa un mensaje para más tarde. Sin confirm:true solo dice qué se programaría. Sale si el servidor está abierto a esa hora (con más de 1 h de retraso no se envía) y con los límites y exclusiones de ese momento.",
            json!({ "type": "object", "properties": {
                "to": to_param(),
                "text": { "type": "string", "description": "Texto a enviar" },
                "at": { "type": "string", "description": "Fecha y hora: 2026-12-24T09:00 (hora de este PC) o con zona horaria" },
                "confirm": { "type": "boolean", "description": "Debe ser true para programarlo" }
            }, "required": ["to", "text", "at"], "additionalProperties": false }), false, true),
        tool("wa_schedule_list", "Mensajes programados", "Lista los mensajes programados y en qué quedaron. Solo lectura.", no_params.clone(), true, false),
        tool("wa_schedule_cancel", "Cancelar mensaje programado", "Cancela un mensaje programado que aún no ha salido.",
            json!({ "type": "object", "properties": {
                "id": { "type": "string", "description": "Identificador de wa_schedule_list" }
            }, "required": ["id"], "additionalProperties": false }), false, false),
        tool("wa_diagnose", "Diagnóstico completo", "Prueba paso a paso ventana, búsqueda, apertura del chat, lectura y un ensayo de envío que se borra sin enviar. Úsalo con un chat de confianza cuando algo falle.",
            json!({ "type": "object", "properties": { "to": to_param() }, "required": ["to"], "additionalProperties": false }), false, false),
        tool("wa_ui_snapshot", "Cambios en la pantalla de WhatsApp", "Compara la estructura de la ventana (sin textos ni nombres) con la guardada, para saber si una actualización de WhatsApp movió algo. Abre antes un chat.",
            json!({ "type": "object", "properties": {
                "save": { "type": "boolean", "description": "Guarda la estructura actual como referencia" }
            }, "additionalProperties": false }), true, false),
        tool("waweb_unanswered", "Clientes sin responder (navegador)", "Lista los chats cuyo último mensaje es del cliente y lleva días sin respuesta. Usa los mensajes guardados en WhatsApp Web; no incluye grupos. Solo lectura.",
            json!({ "type": "object", "properties": {
                "days": { "type": "number", "minimum": 0, "maximum": 365, "description": "Días sin responder, como mínimo (default 1)" }
            }, "additionalProperties": false }), true, false),
        tool("waweb_open", "Abrir pestaña de WhatsApp Web", "Asegura una pestaña propia de WhatsApp Web en Edge (misma sesión, sin QR) y la deja abierta. Úsala antes de las demás waweb_*.", no_params.clone(), false, false),
        tool("waweb_status", "Estado del navegador y la pestaña", "Reporta el estado del navegador conectado (browse status) y si existe la pestaña de WhatsApp Web, con su id, URL y si está ocupada. Solo lectura.", no_params.clone(), true, false),
        tool("waweb_list_chats", "Listar chats (navegador)", "Lista chats recientes leyendo la base local de WhatsApp Web en la pestaña (funciona en segundo plano). Solo lectura.", no_params.clone(), true, false),
        tool("waweb_read_chat", "Leer chat (navegador)", "Abre un chat en la pestaña de WhatsApp Web y devuelve sus últimos mensajes renderizados. Funciona en segundo plano. Solo lectura. response_format: detailed (JSON con remitente/hora, default) o concise (solo texto).",
            json!({ "type": "object", "properties": {
                "to": to_param(),
                "last": { "type": "integer", "minimum": 1, "maximum": 200, "description": "Cuántos mensajes devolver (default 12, máximo 200)" },
                "since": { "type": "string", "description": "Desde esta fecha, AAAA-MM-DD (sube por el historial)" },
                "until": { "type": "string", "description": "Hasta esta fecha, AAAA-MM-DD" },
                "sinceLast": { "type": "boolean", "description": "Solo los mensajes nuevos desde la última lectura con sinceLast" },
                "response_format": response_format_param()
            }, "required": ["to"], "additionalProperties": false }), true, false),
        tool("waweb_search_messages", "Buscar mensajes (navegador)", "Abre el buscador interno del chat en WhatsApp Web, busca un texto y devuelve las coincidencias con el contexto de los mensajes vecinos. Solo lectura.",
            json!({ "type": "object", "properties": {
                "to": to_param(),
                "query": { "type": "string", "description": "Texto a buscar dentro del chat" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Máximo de coincidencias (default 20)" },
                "response_format": response_format_param()
            }, "required": ["to", "query"], "additionalProperties": false }), true, false),
        tool("waweb_send_text", "Enviar mensaje (navegador)", "Envía un mensaje desde la pestaña de WhatsApp Web en segundo plano (no roba el foco). dryRun primero; confirm:true para enviar.",
            json!({ "type": "object", "properties": {
                "to": to_param(), "text": { "type": "string", "description": "Texto a enviar" },
                "dryRun": extra["dryRun"].clone(), "confirm": extra["confirm"].clone(), "idempotencyKey": extra["idempotencyKey"].clone()
            }, "required": ["to", "text"], "additionalProperties": false }), false, true),
        tool("waweb_send_file", "Enviar archivo (navegador)", "Adjunta un archivo (documento) en WhatsApp Web y lo envía con pie de mensaje opcional, en segundo plano. dryRun primero; confirm:true para enviar. Límite: wawebMaxFileBytes (wa-config.json).",
            json!({ "type": "object", "properties": {
                "to": to_param(), "path": { "type": "string", "description": "Ruta absoluta del archivo en este PC" },
                "caption": { "type": "string", "description": "Pie de mensaje opcional" },
                "dryRun": extra["dryRun"].clone(), "confirm": extra["confirm"].clone(), "idempotencyKey": extra["idempotencyKey"].clone()
            }, "required": ["to", "path"], "additionalProperties": false }), false, true),
        tool("waweb_reply", "Responder citando (navegador)", "Responde citando un mensaje del chat en WhatsApp Web: abre el menú del mensaje → Responder, escribe la respuesta y la envía. dryRun primero; confirm:true para enviar.",
            json!({ "type": "object", "properties": {
                "to": to_param(), "text": { "type": "string", "description": "Texto de la respuesta" },
                "quote": { "type": "string", "description": "Fragmento del mensaje a citar (default: el último mensaje entrante)" },
                "dryRun": extra["dryRun"].clone(), "confirm": extra["confirm"].clone(), "idempotencyKey": extra["idempotencyKey"].clone()
            }, "required": ["to", "text"], "additionalProperties": false }), false, true),
        tool("waweb_mark_read", "Marcar chat como leído (navegador)", "Abre el chat y pulsa menú → \"Marcar como leído\" si existe. En WhatsApp Web abrir el chat ya lo marca leído, así que esto es un refuerzo.",
            json!({ "type": "object", "properties": { "to": to_param() }, "required": ["to"], "additionalProperties": false }), false, false),
        tool("waweb_download_media", "Descargar media (navegador)", "En el chat abierto, pulsa el botón de descarga del último mensaje con media (o del que coincida con match) y reporta qué se descargó. No envía nada.",
            json!({ "type": "object", "properties": {
                "to": to_param(),
                "match": { "type": "string", "description": "Texto que debe contener el mensaje con media (opcional)" },
                "last": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Cuántos mensajes mirar hacia atrás (default 20)" }
            }, "required": ["to"], "additionalProperties": false }), false, false),
        tool("waweb_export_contacts", "Exportar contactos a CSV (navegador)", "Lee los contactos de WhatsApp Web y escribe un CSV (id,name,phone) en audit/ o media/. Solo lectura de WhatsApp; el CSV queda en este PC.",
            json!({ "type": "object", "properties": {
                "limit": { "type": "integer", "minimum": 1, "maximum": 5000, "description": "Máximo de contactos (default 500)" },
                "outputDir": { "type": "string", "enum": ["audit", "media"], "description": "Carpeta de destino (default audit)" }
            }, "additionalProperties": false }), false, false),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogo_completo_coherente_y_unico() {
        let tools = tools();
        assert_eq!(tools.len(), 57, "el catálogo debe tener 57 herramientas");
        let mut names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), total, "no puede haber nombres repetidos");

        for expected in [
            "wa_reply",
            "wa_forward",
            "wa_delete_message",
            "wa_search_in_chat",
            "wa_download_media",
            "wa_mark_read",
            "wa_group_info",
            "wa_copy_generate",
            "wa_export_chat",
            "wa_contact_lookup",
            "wa_optout_add",
            "wa_optout_list",
            "wa_optout_remove",
            "wa_client_save",
            "wa_client_list",
            "wa_campaign_control",
            "wa_campaign_report",
            "wa_message_status",
            "wa_transcribe",
            "wa_schedule_add",
            "wa_schedule_list",
            "wa_schedule_cancel",
            "wa_diagnose",
            "wa_ui_snapshot",
            "waweb_unanswered",
            "wa_templates_save",
            "wa_templates_list",
            "wa_config_get",
            "wa_config_set",
            "wa_audit_tail",
            "wa_idem_clear",
            "wa_health",
            "wa_unread_summary",
            "wa_campaign_apply",
            "wa_campaign_send",
            "waweb_send_file",
            "waweb_search_messages",
            "waweb_reply",
            "waweb_mark_read",
            "waweb_download_media",
            "waweb_export_contacts",
            "waweb_status",
        ] {
            assert!(names.contains(&expected), "falta {expected}");
        }

        for t in tools {
            let name = t["name"].as_str().unwrap();
            assert!(!t["title"].as_str().unwrap().is_empty(), "{name}: title");
            assert!(
                !t["description"].as_str().unwrap().is_empty(),
                "{name}: description"
            );
            let schema = &t["inputSchema"];
            assert_eq!(schema["type"], "object", "{name}: inputSchema");
            assert_eq!(
                schema["additionalProperties"], false,
                "{name}: additionalProperties"
            );
            assert_eq!(t["outputSchema"]["type"], "object", "{name}: outputSchema");
            let ann = &t["annotations"];
            assert!(ann["readOnlyHint"].is_boolean(), "{name}: readOnlyHint");
            assert!(
                ann["destructiveHint"].is_boolean(),
                "{name}: destructiveHint"
            );
            // Envíos nunca se anuncian como solo lectura.
            if name == "wa_send_text"
                || name.starts_with("waweb_send")
                || name == "wa_reply"
                || name == "waweb_reply"
                || name == "wa_campaign_send"
            {
                assert_eq!(
                    ann["readOnlyHint"], false,
                    "{name}: un envío no es readOnly"
                );
                assert_eq!(
                    ann["destructiveHint"], true,
                    "{name}: un envío es destructivo"
                );
            }
            if ann["readOnlyHint"] == true {
                assert_eq!(
                    ann["destructiveHint"], false,
                    "{name}: una lectura no es destructiva"
                );
            }
        }
    }

    #[test]
    fn esquemas_niegan_propiedades_extra_y_exigen_lo_necesario() {
        let by_name = |n: &str| tools().iter().find(|t| t["name"] == n).cloned().unwrap();
        let reply = by_name("wa_reply");
        let required: Vec<&str> = reply["inputSchema"]["required"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(required, vec!["to", "text"]);
        let del = by_name("wa_delete_message");
        assert!(del["inputSchema"]["properties"]["confirmDelete"].is_object());
        let cfg = by_name("wa_config_set");
        assert!(cfg["inputSchema"]["properties"]["value"].is_object());
        let fmt = by_name("wa_export_chat");
        let enum_vals: Vec<&str> = fmt["inputSchema"]["properties"]["format"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(enum_vals, vec!["txt", "md", "json"]);
    }
}
