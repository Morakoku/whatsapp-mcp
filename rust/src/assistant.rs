//! assistant - lógica pura de las herramientas del asistente que no tocan la UI:
//! copy con humanizer, exportación de chats, opt-out, plantillas, configuración,
//! cola de auditoría, salud y aplicación de planes de campaña.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::campaign::{ContactRecord, DateTime, State as CampaignState, Timestamp};
use crate::humanizer::{check_copy, humanize, HumanizeOptions};
use crate::util;

// --- JSON en disco ---

/// Lee un archivo JSON de objeto; si no existe devuelve un mapa vacío.
pub fn load_json_object(path: &Path) -> Result<Map<String, Value>, String> {
    match std::fs::read_to_string(path) {
        Ok(txt) => {
            let value: Value = serde_json::from_str(txt.trim_start_matches('\u{feff}'))
                .map_err(|e| format!("JSON ilegible en {}: {e}", path.display()))?;
            match value {
                Value::Object(map) => Ok(map),
                _ => Err(format!("{} no es un objeto JSON.", path.display())),
            }
        }
        Err(_) => Ok(Map::new()),
    }
}

/// Escribe JSON con 2 espacios + salto final, de forma atómica (tmp + rename).
pub fn save_json(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("No se pudo crear {}: {e}", dir.display()))?;
        }
    }
    let mut txt = serde_json::to_string_pretty(value)
        .map_err(|e| format!("No se pudo serializar el JSON: {e}"))?;
    txt.push('\n');
    let tmp = PathBuf::from(format!("{}.tmp", path.display()));
    std::fs::write(&tmp, txt).map_err(|e| format!("No se pudo escribir {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("No se pudo escribir {}: {e}", path.display()))
}

// --- Configuración (wa-config.json) ---

/// Valores por defecto (espejo de los DEFAULTS del servidor JS).
pub fn default_config_json() -> Value {
    json!({
        "allowlist": [],
        "allowedRoots": [],
        "cooldownHoursPerContact": 6,
        "dailyLimitPerContact": 30,
        "minSendIntervalMs": 2000,
        "quietHours": { "enabled": false, "start": 20, "end": 7 },
        "timeouts": { "appMs": 180000, "browseMs": 180000 },
        "audit": { "maxBytes": 5242880, "keepFiles": 3 },
        "privacyMode": false,
        "wawebMaxFileBytes": 16777216
    })
}

/// Valor anidado por clave con puntos (`quietHours.start`).
pub fn get_nested<'a>(root: &'a Value, key: &str) -> Option<&'a Value> {
    let mut cur = root;
    for part in key.split('.') {
        cur = cur.get(part)?;
    }
    Some(cur)
}

/// Asigna un valor anidado creando los objetos intermedios que falten.
pub fn set_nested(root: &mut Value, key: &str, value: Value) -> Result<(), String> {
    let parts: Vec<&str> = key.split('.').collect();
    for p in &parts {
        if p.is_empty()
            || !p
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(format!(
                "Clave inválida \"{key}\": usa segmentos alfanuméricos separados por punto (p.ej. quietHours.start)."
            ));
        }
    }
    let mut cur = root;
    for (i, p) in parts.iter().enumerate() {
        let obj = cur.as_object_mut().ok_or_else(|| {
            format!("La clave \"{key}\" choca con un valor existente que no es un objeto.")
        })?;
        if i == parts.len() - 1 {
            obj.insert(p.to_string(), value);
            return Ok(());
        }
        let entry = obj.entry(p.to_string()).or_insert_with(|| json!({}));
        if !entry.is_object() {
            return Err(format!(
                "La clave \"{p}\" no es un objeto; no se puede anidar \"{key}\"."
            ));
        }
        cur = entry;
    }
    Ok(())
}

/// Devuelve la configuración actual (o los valores por defecto si no existe).
pub fn config_get(path: &Path) -> Result<Value, String> {
    match std::fs::read_to_string(path) {
        Ok(txt) => {
            let value: Value = serde_json::from_str(txt.trim_start_matches('\u{feff}'))
                .map_err(|e| format!("No se pudo interpretar wa-config.json: {e}"))?;
            if !value.is_object() {
                return Err("wa-config.json no es un objeto JSON.".to_string());
            }
            Ok(json!({ "path": path.display().to_string(), "exists": true, "config": value }))
        }
        Err(_) => Ok(json!({
            "path": path.display().to_string(),
            "exists": false,
            "config": default_config_json(),
            "note": "No existe wa-config.json: se muestran los valores por defecto."
        })),
    }
}

/// Escribe una clave (con backup `.bak` del archivo anterior) y devuelve el resultado.
pub fn config_set(path: &Path, key: &str, value: Value) -> Result<Value, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err(
            "Falta el parámetro \"key\" (string no vacío, p.ej. \"quietHours.start\").".to_string(),
        );
    }
    let mut root = match load_json_object(path) {
        Ok(map) => Value::Object(map),
        Err(e) => {
            return Err(format!(
                "No se pudo interpretar wa-config.json: {e}. Repáralo antes de escribir."
            ))
        }
    };
    set_nested(&mut root, key, value)?;
    let backup = if path.exists() {
        let bak = PathBuf::from(format!("{}.bak", path.display()));
        std::fs::copy(path, &bak)
            .map_err(|e| format!("No se pudo escribir el backup {}: {e}", bak.display()))?;
        Some(bak)
    } else {
        None
    };
    save_json(path, &root)?;
    Ok(json!({
        "path": path.display().to_string(),
        "key": key,
        "backup": backup.map(|b| b.display().to_string()),
        "config": root
    }))
}

// --- Opt-out ---

/// Identidad canónica de un contacto: dígitos si hay número, si no el nombre
/// plegado (minúsculas, sin acentos ni espacios).
pub fn contact_identity(s: &str) -> String {
    let n = util::normalize_to(s);
    let digits: String = n.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 6 {
        digits
    } else {
        util::fold(&n)
    }
}

/// ¿Dos contactos son el mismo? Igualdad de identidad o sufijo numérico
/// (con al menos 8 dígitos: "+57 300 111 2233" == "3001112233").
pub fn same_contact(a: &str, b: &str) -> bool {
    // Cubre los nombres que `contact_identity` deja vacíos (otros alfabetos, emojis).
    if crate::uia_app::same_recipient(a, b) {
        return true;
    }
    let ka = contact_identity(a);
    let kb = contact_identity(b);
    if ka == kb {
        return !ka.is_empty();
    }
    let numeric = |k: &str| !k.is_empty() && k.chars().all(|c| c.is_ascii_digit());
    if numeric(&ka) && numeric(&kb) {
        let (short, long) = if ka.len() <= kb.len() {
            (ka.as_str(), kb.as_str())
        } else {
            (kb.as_str(), ka.as_str())
        };
        return short.len() >= 8 && long.ends_with(short);
    }
    false
}

/// Lista de contactos que pidieron no recibir mensajes (array o `{ "contacts": [] }`).
/// Sin archivo está vacía; si el archivo existe pero no se entiende, es un error: darla
/// por vacía permitiría escribir a quien pidió que no.
pub fn load_optout(path: &Path) -> Result<Vec<String>, String> {
    let bad = |why: String| format!("wa-optout.json ilegible: {why}");
    let txt = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(bad(e.to_string())),
    };
    let value: Value =
        serde_json::from_str(txt.trim_start_matches('\u{feff}')).map_err(|e| bad(e.to_string()))?;
    value
        .get("contacts")
        .unwrap_or(&value)
        .as_array()
        .and_then(|a| a.iter().map(|c| c.as_str().map(str::to_string)).collect())
        .ok_or_else(|| bad("debe ser una lista de textos".to_string()))
}

/// Añade un contacto al opt-out (sin duplicados).
pub fn optout_add(path: &Path, contact: &str) -> Result<Value, String> {
    let c = util::normalize_to(contact);
    if c.is_empty() {
        return Err("Falta el parámetro \"contact\" (string no vacío).".to_string());
    }
    let mut list = load_optout(path)?;
    if list.iter().any(|x| same_contact(x, &c)) {
        return Ok(json!({ "added": false, "contact": c, "total": list.len(), "contacts": list }));
    }
    list.push(c.clone());
    save_json(path, &json!(list))?;
    Ok(json!({ "added": true, "contact": c, "total": list.len(), "contacts": list }))
}

/// ¿El contacto está en la lista de opt-out?
pub fn is_opted_out(path: &Path, to: &str) -> Result<bool, String> {
    let list = load_optout(path)?;
    Ok(list.iter().any(|x| same_contact(x, to)))
}

// --- Plantillas ---

fn valid_template_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

pub fn templates_save(path: &Path, name: &str, text: &str) -> Result<Value, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Falta el parámetro \"name\" (string no vacío).".to_string());
    }
    if !valid_template_name(name) {
        return Err("El nombre de la plantilla solo admite letras, números, punto, guion y guion bajo (máx. 64).".to_string());
    }
    if text.trim().is_empty() {
        return Err("Falta el parámetro \"text\" (string no vacío).".to_string());
    }
    let mut map = load_json_object(path)?;
    map.insert(
        name.to_string(),
        json!({ "text": text, "savedAt": DateTime::now().to_iso_utc() }),
    );
    save_json(path, &Value::Object(map.clone()))?;
    Ok(json!({ "name": name, "saved": true, "total": map.len() }))
}

pub fn templates_list(path: &Path) -> Result<Vec<Value>, String> {
    let map = load_json_object(path)?;
    let mut names: Vec<String> = map.keys().cloned().collect();
    names.sort();
    Ok(names
        .into_iter()
        .map(|n| {
            let e = &map[&n];
            json!({
                "name": n,
                "text": e.get("text").and_then(Value::as_str).unwrap_or(""),
                "savedAt": e.get("savedAt").cloned().unwrap_or(Value::Null)
            })
        })
        .collect())
}

// --- Exportación de chats ---

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Txt,
    Md,
    Json,
}

impl ExportFormat {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "txt" | "text" => Some(Self::Txt),
            "md" | "markdown" => Some(Self::Md),
            "json" => Some(Self::Json),
            _ => None,
        }
    }
    pub fn ext(&self) -> &'static str {
        match self {
            Self::Txt => "txt",
            Self::Md => "md",
            Self::Json => "json",
        }
    }
}

/// Cuerpo del archivo exportado según el formato.
pub fn export_body(
    to: &str,
    last: i64,
    format: ExportFormat,
    content: &str,
    now_iso: &str,
) -> String {
    let content = content.trim_end();
    match format {
        ExportFormat::Txt => format!("{content}\n"),
        ExportFormat::Md => format!(
            "# Chat: {to}\n\n_Exportado: {now_iso} · últimos {last} mensajes_\n\n{content}\n"
        ),
        ExportFormat::Json => serde_json::to_string_pretty(&json!({
            "to": to,
            "exportedAt": now_iso,
            "last": last,
            "messages": content.lines().map(str::to_string).collect::<Vec<_>>()
        }))
        .unwrap_or_else(|_| "{}".to_string()),
    }
}

/// Nombre de archivo seguro y ordenable: `chat-<contacto>-<fecha>.<ext>`.
pub fn export_file_name(to: &str, parts: crate::campaign::DateParts, ext: &str) -> String {
    let mut slug = String::new();
    let mut prev_sep = false;
    for ch in to.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep {
            slug.push('_');
            prev_sep = true;
        }
        if slug.len() >= 40 {
            break;
        }
    }
    let slug = slug.trim_matches('_');
    let slug = if slug.is_empty() { "chat" } else { slug };
    format!(
        "chat-{}-{:04}{:02}{:02}-{:02}{:02}{:02}.{}",
        slug, parts.year, parts.month, parts.day, parts.hour, parts.minute, parts.second, ext
    )
}

/// Marca de tiempo compacta para nombres de archivo: YYYYMMDD-HHMMSS.
pub fn compact_timestamp(parts: crate::campaign::DateParts) -> String {
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        parts.year, parts.month, parts.day, parts.hour, parts.minute, parts.second
    )
}

// --- CSV (para waweb_export_contacts) ---

pub fn csv_escape(value: &str) -> String {
    if value.contains(['"', ',', '\r', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

pub fn to_csv(rows: &[Value], cols: &[&str]) -> String {
    let mut lines = vec![cols
        .iter()
        .map(|c| csv_escape(c))
        .collect::<Vec<_>>()
        .join(",")];
    for row in rows {
        let mut cells = Vec::with_capacity(cols.len());
        for c in cols {
            let s = row
                .get(*c)
                .map(|v| match v {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                })
                .unwrap_or_default();
            cells.push(csv_escape(&s));
        }
        lines.push(cells.join(","));
    }
    lines.join("\r\n")
}

// --- Resumen de no leídos ---

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadChat {
    pub unread: u32,
    pub summary: String,
}

/// Parsea la salida de `wa.ps1 chats` quedándose con las líneas con no leídos.
pub fn parse_unread_chats(text: &str) -> Vec<UnreadChat> {
    const PREFIXES: [&str; 6] = [
        "unread messages ",
        "unread message ",
        "mensajes no leídos ",
        "mensaje no leído ",
        "mensajes sin leer ",
        "mensaje sin leer ",
    ];
    let mut out = Vec::new();
    for line in text.lines() {
        let mut l = line.trim();
        if l.is_empty() {
            continue;
        }
        for p in ["Ver estado ", "View status "] {
            if l.to_lowercase().starts_with(&p.to_lowercase()) {
                l = l.get(p.len()..).unwrap_or("").trim_start();
                break;
            }
        }
        let Some((first, rest)) = l.split_once(' ') else {
            continue;
        };
        let Ok(unread) = first.parse::<u32>() else {
            continue;
        };
        let lower = rest.to_lowercase();
        for p in PREFIXES {
            if lower.starts_with(p) {
                if let Some(summary) = rest.get(p.len()..) {
                    let summary = summary.trim();
                    if !summary.is_empty() {
                        out.push(UnreadChat {
                            unread,
                            summary: summary.to_string(),
                        });
                    }
                }
                break;
            }
        }
    }
    out
}

/// Texto legible del resumen de no leídos.
pub fn unread_summary_text(chats: &[UnreadChat]) -> String {
    if chats.is_empty() {
        return "No hay chats con mensajes sin leer.".to_string();
    }
    let mut out = format!("{} chat(s) con mensajes sin leer:\n", chats.len());
    for c in chats {
        out.push_str(&format!("- ({}) {}\n", c.unread, c.summary));
    }
    out.trim_end().to_string()
}

// --- Copy con humanizer ---

/// Genera variantes de copy y adjunta el chequeo anti-IA/anti-spam de cada una.
pub fn copy_generate(o: &HumanizeOptions) -> Value {
    let variants = humanize(o);
    let items: Vec<Value> = variants
        .iter()
        .map(|v| {
            let check = check_copy(&v.text);
            json!({
                "text": v.text,
                "chars": v.chars,
                "check": { "ok": check.ok, "tells": check.tells, "spam": check.spam }
            })
        })
        .collect();
    json!({
        "objetivo": o.objetivo,
        "tono": o.tono,
        "idioma": o.idioma,
        "count": items.len(),
        "variants": items
    })
}

// --- Aplicar plan de campaña ---

/// Marca en `campaign-state.json` los envíos de un plan (no envía nada).
pub fn campaign_apply(state_path: &Path, plan: &Value) -> Result<Value, String> {
    let queue = plan
        .get("queue")
        .and_then(Value::as_array)
        .or_else(|| plan.as_array())
        .ok_or_else(|| {
            "Plan de campaña inválido: se esperaba {queue:[...]} o una lista de mensajes."
                .to_string()
        })?;
    let mut st: CampaignState = crate::campaign::load_state(state_path);
    let mut aplicados = 0usize;
    let mut omitidos = 0usize;
    let mut max_ts: Option<DateTime> = None;
    for item in queue {
        let Some(contact) = item
            .get("contact")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|c| !c.is_empty())
        else {
            omitidos += 1;
            continue;
        };
        let at = item
            .get("scheduledAt")
            .and_then(Value::as_str)
            .and_then(DateTime::parse)
            .unwrap_or_else(DateTime::now);
        st.contacts.insert(
            contact.to_string(),
            ContactRecord {
                last_at: Some(Timestamp::Text(at.to_iso_utc())),
            },
        );
        max_ts = Some(match max_ts {
            Some(m) if m >= at => m,
            _ => at,
        });
        aplicados += 1;
    }
    if let Some(mt) = max_ts {
        let prev = st
            .last_campaign_at
            .as_ref()
            .and_then(Timestamp::to_datetime);
        if prev.map(|p| p < mt).unwrap_or(true) {
            st.last_campaign_at = Some(Timestamp::Text(mt.to_iso_utc()));
        }
    }
    crate::campaign::save_state(state_path, &st)?;
    Ok(json!({
        "aplicados": aplicados,
        "omitidos": omitidos,
        "file": state_path.display().to_string()
    }))
}

// --- Salud ---

/// Datos para el chequeo de `wa_health` (los canales ya ejecutados).
pub struct HealthChecks<'a> {
    pub version: &'a str,
    pub app: Result<String, String>,
    pub browse: Result<String, String>,
    pub config_path: &'a Path,
    pub data_dir: &'a Path,
}

/// Informe de salud: `(ok_general, json)`. ok = auditoría usable y config válida.
pub fn health_report(c: HealthChecks<'_>) -> (bool, Value) {
    let app_ok = c.app.is_ok();
    let browse_ok = c.browse.is_ok();
    let app_detail = match &c.app {
        Ok(t) => util::truncate(t.trim(), 400),
        Err(e) => util::truncate(e, 400),
    };
    let browse_detail = match &c.browse {
        Ok(t) => util::truncate(t.trim(), 400),
        Err(e) => util::truncate(e, 400),
    };
    let (cfg_ok, cfg_healthy, cfg_detail) = match crate::config::read(c.config_path) {
        (_, Some(problem)) => (false, false, problem),
        (Value::Null, None) => (
            false,
            true,
            "wa-config.json no existe: se usan los valores por defecto.".to_string(),
        ),
        _ => (true, true, "wa-config.json legible.".to_string()),
    };
    let audit_ok = std::fs::create_dir_all(c.data_dir).is_ok();
    let audit_file = c.data_dir.join("whatsapp-mcp-audit.jsonl");
    let audit_bytes = std::fs::metadata(&audit_file).map(|m| m.len()).unwrap_or(0);
    let exports_dir = c.data_dir.join("exports");
    let exports = std::fs::read_dir(&exports_dir)
        .map(|rd| rd.flatten().count())
        .unwrap_or(0);
    let ok = cfg_healthy && audit_ok;
    (
        ok,
        json!({
            "ok": ok,
            "version": c.version,
            "app": { "ok": app_ok, "detail": app_detail },
            "browse": { "ok": browse_ok, "detail": browse_detail },
            "config": {
                "ok": cfg_ok,
                "path": c.config_path.display().to_string(),
                "detail": cfg_detail
            },
            "audit": {
                "ok": audit_ok,
                "dir": c.data_dir.display().to_string(),
                "file": audit_file.display().to_string(),
                "bytes": audit_bytes,
                "exports": exports
            },
            "canales": { "app": app_ok, "browse": browse_ok }
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_dir(tag: &str) -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!(
            "wa-assistant-{}-{}-{}",
            tag,
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn config_get_sin_archivo_muestra_defaults() {
        let dir = temp_dir("cfg-get");
        let path = dir.join("wa-config.json");
        let out = config_get(&path).unwrap();
        assert_eq!(out["exists"], false);
        assert_eq!(out["config"]["minSendIntervalMs"], 2000);
        assert!(out["note"].as_str().unwrap().contains("por defecto"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn config_set_anida_hace_backup_y_valida() {
        let dir = temp_dir("cfg-set");
        let path = dir.join("wa-config.json");
        std::fs::write(&path, r#"{"quietHours":{"enabled":false}}"#).unwrap();

        let out = config_set(&path, "quietHours.start", json!(21)).unwrap();
        assert_eq!(out["config"]["quietHours"]["start"], 21);
        assert_eq!(out["config"]["quietHours"]["enabled"], false);
        assert!(dir.join("wa-config.json.bak").exists(), "debe haber backup");

        // El backup conserva la versión anterior.
        let bak = config_get(&dir.join("wa-config.json.bak")).unwrap();
        assert!(bak["config"]["quietHours"].get("start").is_none());

        // Sobrescribe una clave existente y crea objetos intermedios.
        config_set(&path, "timeouts.appMs", json!(60000)).unwrap();
        config_set(&path, "nueva.clave.profunda", json!("x")).unwrap();
        let all = config_get(&path).unwrap();
        assert_eq!(all["config"]["timeouts"]["appMs"], 60000);
        assert_eq!(all["config"]["nueva"]["clave"]["profunda"], "x");
        assert_eq!(
            get_nested(&all["config"], "timeouts.appMs"),
            Some(&json!(60000))
        );
        assert!(get_nested(&all["config"], "no.existe").is_none());

        let bad_key = config_set(&path, "a..b", json!(1));
        assert!(bad_key.unwrap_err().contains("Clave inválida"));
        let bad_nest = config_set(&path, "quietHours.enabled.x", json!(1));
        assert!(bad_nest.unwrap_err().contains("no es un objeto"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn config_set_no_pisa_json_invalido() {
        let dir = temp_dir("cfg-bad");
        let path = dir.join("wa-config.json");
        std::fs::write(&path, "{esto no es json").unwrap();
        let err = config_set(&path, "x", json!(1)).unwrap_err();
        assert!(err.contains("wa-config"), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{esto no es json");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn optout_segun_los_casos_compartidos() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/recipients.json");
        let cases: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for c in cases["optOut"].as_array().unwrap() {
            let (a, b) = (c[0].as_str().unwrap(), c[1].as_str().unwrap());
            assert_eq!(same_contact(a, b), c[2].as_bool().unwrap(), "{a:?} / {b:?}");
        }
    }

    #[test]
    fn optout_agrega_dedup_y_detecta() {
        let dir = temp_dir("optout");
        let path = dir.join("wa-optout.json");
        assert!(load_optout(&path).unwrap().is_empty());
        assert!(!is_opted_out(&path, "3001112233").unwrap());

        let first = optout_add(&path, "+57 300 111 2233").unwrap();
        assert_eq!(first["added"], true);
        let dup = optout_add(&path, "3001112233").unwrap();
        assert_eq!(dup["added"], false, "mismo número con otro formato");
        assert_eq!(dup["total"], 1);

        optout_add(&path, "María José").unwrap();
        assert!(is_opted_out(&path, "573001112233").unwrap());
        assert!(
            is_opted_out(&path, "3001112233").unwrap(),
            "el número sin prefijo de país coincide por sufijo"
        );
        assert!(
            is_opted_out(&path, "maria jose").unwrap(),
            "nombres sin acentos ni espacios"
        );
        assert!(!is_opted_out(&path, "3009999999").unwrap());
        assert!(optout_add(&path, "  ").is_err());

        let list = load_optout(&path).unwrap();
        assert_eq!(list.len(), 2);

        // Dañado: error, y añadir no pisa lo que había.
        for bad in ["[\"300", "{}", "\"300\"", "[3001112233]", ""] {
            std::fs::write(&path, bad).unwrap();
            assert!(load_optout(&path).is_err(), "{bad:?}");
            assert!(optout_add(&path, "Ana").is_err(), "{bad:?}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), bad);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn plantillas_guardan_y_listan_ordenadas() {
        let dir = temp_dir("tpl");
        let path = dir.join("wa-templates.json");
        assert!(templates_list(&path).unwrap().is_empty());
        templates_save(&path, "bienvenida", "Hola {nombre}").unwrap();
        templates_save(&path, "cobro", "Te escribo por la factura").unwrap();
        templates_save(&path, "bienvenida", "Hola de nuevo").unwrap();

        let list = templates_list(&path).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["name"], "bienvenida");
        assert_eq!(list[0]["text"], "Hola de nuevo");
        assert_eq!(list[1]["name"], "cobro");

        assert!(templates_save(&path, "", "x").is_err());
        assert!(templates_save(&path, "con espacio", "x").is_err());
        assert!(templates_save(&path, "ok", "  ").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn export_formatea_txt_md_json() {
        let content = "Ana: hola\nBeto: qué más";
        let now = "2026-12-16T10:00:00.000Z";
        let txt = export_body("300", 2, ExportFormat::Txt, content, now);
        assert_eq!(txt, "Ana: hola\nBeto: qué más\n");

        let md = export_body("300", 2, ExportFormat::Md, content, now);
        assert!(md.starts_with("# Chat: 300"));
        assert!(md.contains("últimos 2 mensajes"));
        assert!(md.contains("Beto: qué más"));

        let js = export_body("300", 2, ExportFormat::Json, content, now);
        let v: Value = serde_json::from_str(&js).unwrap();
        assert_eq!(v["to"], "300");
        assert_eq!(v["messages"].as_array().unwrap().len(), 2);

        assert_eq!(ExportFormat::parse("MD"), Some(ExportFormat::Md));
        assert_eq!(ExportFormat::parse("json"), Some(ExportFormat::Json));
        assert_eq!(ExportFormat::parse("pdf"), None);
        assert_eq!(ExportFormat::Md.ext(), "md");
    }

    #[test]
    fn nombre_de_export_seguro() {
        let parts = DateTime::from_local(2026, 12, 16, 9, 5, 7).local_parts();
        let name = export_file_name("+57 300 111 2233", parts, "txt");
        assert_eq!(name, "chat-57_300_111_2233-20261216-090507.txt");
        let weird = export_file_name("../../etc/passwd", parts, "md");
        assert!(!weird.contains(".."), "{weird}");
        assert!(!weird.contains('/'), "{weird}");
        let empty = export_file_name("///", parts, "json");
        assert!(empty.starts_with("chat-chat-"), "{empty}");
    }

    #[test]
    fn marca_de_tiempo_compacta() {
        let parts = DateTime::from_local(2026, 1, 5, 7, 8, 9).local_parts();
        assert_eq!(compact_timestamp(parts), "20260105-070809");
    }

    #[test]
    fn csv_escapa_comillas_y_comas() {
        assert_eq!(csv_escape("simple"), "simple");
        assert_eq!(csv_escape("a,b"), "\"a,b\"");
        assert_eq!(csv_escape("di \"hola\""), "\"di \"\"hola\"\"\"");
        let rows = vec![
            json!({"id": "1", "name": "Ana, la jefa", "phone": "300"}),
            json!({"id": "2", "name": "Beto \"B\"", "phone": "301"}),
        ];
        let csv = to_csv(&rows, &["id", "name", "phone"]);
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert_eq!(lines[0], "id,name,phone");
        assert_eq!(lines[1], "1,\"Ana, la jefa\",300");
        assert_eq!(lines[2], "2,\"Beto \"\"B\"\"\",301");
    }

    #[test]
    fn parsea_no_leidos_en_es_y_en() {
        let text = "Ver estado 3 unread messages Ana 4:15 PM hola\n\
                    2 mensajes no leídos Beto 9:05 a.m. ¿pedido?\n\
                    Juan 10:05 AM sin no leídos\n\
                    1 unread message Carla 8:00 PM oye\n\
                    5 mensajes sin leer Grupo equipo 7:30 PM reunión\n";
        let chats = parse_unread_chats(text);
        assert_eq!(chats.len(), 4);
        assert_eq!(
            chats[0],
            UnreadChat {
                unread: 3,
                summary: "Ana 4:15 PM hola".into()
            }
        );
        assert_eq!(
            chats[1],
            UnreadChat {
                unread: 2,
                summary: "Beto 9:05 a.m. ¿pedido?".into()
            }
        );
        assert_eq!(chats[2].unread, 1);
        assert_eq!(chats[3].unread, 5);

        let resumen = unread_summary_text(&chats);
        assert!(resumen.contains("4 chat(s)"));
        assert!(resumen.contains("- (2) Beto"));
        assert_eq!(
            unread_summary_text(&[]),
            "No hay chats con mensajes sin leer."
        );
    }

    #[test]
    fn copy_generado_es_limpio_y_acotado() {
        let o = HumanizeOptions {
            objetivo: "reactivar".into(),
            nombre: "Ana".into(),
            tema: "el pedido".into(),
            n: 3,
            max_chars: 120,
            seed: Some(7),
            ..Default::default()
        };
        let out = copy_generate(&o);
        let variants = out["variants"].as_array().unwrap();
        assert_eq!(variants.len(), 3);
        for v in variants {
            assert!(v["check"]["ok"].as_bool().unwrap(), "{v}");
            assert!(v["chars"].as_u64().unwrap() <= 120);
            assert!(v["text"].as_str().unwrap().contains("Ana"));
        }
        assert_eq!(out["count"], 3);
    }

    #[test]
    fn campaign_apply_marca_envios_en_el_estado() {
        let dir = temp_dir("campaign-apply");
        let state_path = dir.join("campaign-state.json");
        std::fs::write(
            &state_path,
            r#"{"lastCampaignAt":null,"contacts":{},"optOut":["300999"]}"#,
        )
        .unwrap();
        let plan = json!({
            "queue": [
                {"contact": "3001112233", "scheduledAt": "2026-01-15T14:00:00.000Z"},
                {"contact": "3004445555", "scheduledAt": "2026-01-15T15:00:00.000Z"},
                {"contact": "", "scheduledAt": "2026-01-15T16:00:00.000Z"}
            ]
        });
        let out = campaign_apply(&state_path, &plan).unwrap();
        assert_eq!(out["aplicados"], 2);
        assert_eq!(out["omitidos"], 1);

        let st = crate::campaign::load_state(&state_path);
        assert!(st.contacts.contains_key("3001112233"));
        assert_eq!(
            st.last_campaign_at,
            Some(Timestamp::Text("2026-01-15T15:00:00.000Z".to_string()))
        );
        assert_eq!(st.opt_out, vec!["300999".to_string()], "conserva opt-out");

        // Un plan como array directo también vale.
        let out2 = campaign_apply(&state_path, &json!([{"contact": "3007778888"}])).unwrap();
        assert_eq!(out2["aplicados"], 1);

        let bad = campaign_apply(&state_path, &json!({"nada": 1}));
        assert!(bad.unwrap_err().contains("Plan de campaña inválido"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn salud_reporta_canales_config_y_auditoria() {
        let dir = temp_dir("health");
        let cfg_path = dir.join("wa-config.json");
        let audit_dir = dir.join("audit");

        // Sin config (defaults) la salud general sigue ok.
        let (ok, report) = health_report(HealthChecks {
            version: "0.1.1",
            app: Ok("ventana ok".into()),
            browse: Err("sin navegador".into()),
            config_path: &cfg_path,
            data_dir: &audit_dir,
        });
        assert!(ok, "{report}");
        assert_eq!(report["version"], "0.1.1");
        assert_eq!(report["app"]["ok"], true);
        assert_eq!(report["browse"]["ok"], false);
        assert_eq!(report["config"]["ok"], false);
        assert!(report["config"]["detail"]
            .as_str()
            .unwrap()
            .contains("valores por defecto"));
        assert_eq!(report["audit"]["ok"], true);

        // Config corrupta: salud degradada.
        std::fs::write(&cfg_path, "{roto").unwrap();
        let (ok, report) = health_report(HealthChecks {
            version: "0.1.1",
            app: Err("app cerrada".into()),
            browse: Ok("tabs ok".into()),
            config_path: &cfg_path,
            data_dir: &audit_dir,
        });
        assert!(!ok);
        assert_eq!(report["config"]["ok"], false);
        assert_eq!(report["canales"]["app"], false);
        assert_eq!(report["canales"]["browse"], true);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_json_es_atomico_y_redondo() {
        let dir = temp_dir("save");
        let path = dir.join("sub").join("x.json");
        save_json(&path, &json!({"a": 1})).unwrap();
        assert_eq!(load_json_object(&path).unwrap()["a"], 1);
        assert!(!Path::new(&format!("{}.tmp", path.display())).exists());
        std::fs::write(&path, "[1,2]").unwrap();
        assert!(load_json_object(&path)
            .unwrap_err()
            .contains("no es un objeto"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
