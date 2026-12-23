//! web - scripts de Playwright para WhatsApp Web y ayudas puras del canal navegador.
//!
//! Portado de `mcp-server.js` (versión JS congelada): mismos selectores y flujo,
//! pero los scripts se construyen aquí para poder probarlos sin navegador.

use serde_json::Value;

/// Pestaña del navegador tal como la lista `browse tabs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    pub id: String,
    pub url: String,
    pub title: String,
    pub busy: bool,
}

/// Rellena una plantilla de una sola pasada: `__CLAVE__` -> valor.
/// Los valores no se vuelven a escanear (un texto de usuario con `__X__` no se sustituye).
pub fn render_template(tpl: &str, vars: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(tpl.len());
    let mut rest = tpl;
    while let Some(i) = rest.find("__") {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        let mut matched = false;
        for (name, val) in vars {
            let token = format!("__{}__", name);
            if after.starts_with(&token) {
                out.push_str(val);
                rest = &after[token.len()..];
                matched = true;
                break;
            }
        }
        if !matched {
            out.push_str("__");
            rest = &after[2..];
        }
    }
    out.push_str(rest);
    out
}

/// Literal JS de un string (JSON es un subconjunto válido de JS).
pub fn js_str(v: &str) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "\"\"".to_string())
}

/// Base64 estándar (RFC 4648) sin dependencias.
pub fn base64_encode(data: &[u8]) -> String {
    const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            B64[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Tipo MIME aproximado por extensión (para adjuntos de WhatsApp Web).
pub fn mime_type_for(file_name: &str) -> &'static str {
    let ext = std::path::Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "xml" => "application/xml",
        "html" => "text/html",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "zip" => "application/zip",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        _ => "application/octet-stream",
    }
}

/// Parser tolerante de `browse tabs` (texto de tabla o JSON) -> pestañas.
pub fn parse_browse_tabs(text: &str) -> Vec<Tab> {
    let raw = text.trim();
    if raw.is_empty() {
        return Vec::new();
    }
    if raw.starts_with('[') || raw.starts_with('{') {
        if let Ok(data) = serde_json::from_str::<Value>(raw) {
            let list = if data.is_array() {
                data.as_array().cloned().unwrap_or_default()
            } else {
                data.get("tabs")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
            };
            let mut out = Vec::new();
            for t in list {
                if !t.is_object() {
                    continue;
                }
                let id = t
                    .get("id")
                    .or_else(|| t.get("chosenId"))
                    .or_else(|| t.get("tabId"))
                    .or_else(|| t.get("tab"));
                let id = match id {
                    Some(Value::String(s)) => s.clone(),
                    Some(Value::Number(n)) => n.to_string(),
                    _ => continue,
                };
                let url = t
                    .get("url")
                    .or_else(|| t.get("tabUrl"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if url.is_empty() {
                    continue;
                }
                let title = t.get("title").and_then(Value::as_str).unwrap_or("");
                let state = t.get("state").and_then(Value::as_str).unwrap_or("");
                let busy = t.get("busy").and_then(Value::as_bool).unwrap_or(false)
                    || matches!(state.to_lowercase().as_str(), "busy" | "ocupado");
                out.push(Tab {
                    id,
                    url: url.to_string(),
                    title: title.to_string(),
                    busy,
                });
            }
            return out;
        }
    }

    let mut out = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for line in raw.lines() {
        let l = line.trim();
        if l.is_empty() || l.chars().all(|c| "-=_|+ ".contains(c)) {
            continue;
        }
        let Some((idx, raw_url)) = find_url(l) else {
            continue;
        };
        let url = raw_url.trim_end_matches([')', ',', '.', ';']).to_string();
        if url.is_empty() {
            continue;
        }
        let before = l[..idx].trim().trim_end_matches([':', '-', '|']).trim();
        let after = l[idx + raw_url.len()..]
            .trim()
            .trim_start_matches([':', '-', '|'])
            .trim();
        let before_tok = last_token(before);
        let after_tok = first_token(after);
        let has_before = !before_tok.is_empty();
        let id = if has_before { before_tok } else { after_tok };
        if id.is_empty() {
            continue;
        }
        let key = format!("{} {}", id, url);
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let title_src = if has_before { after } else { before };
        let title = strip_busy_words(title_src);
        let low = l.to_lowercase();
        let busy = ["busy", "ocupado", "ocupada", "in use", "en uso"]
            .iter()
            .any(|w| low.contains(w));
        out.push(Tab {
            id,
            url,
            title,
            busy,
        });
    }
    out
}

fn find_url(line: &str) -> Option<(usize, &str)> {
    let idx = match (line.find("http://"), line.find("https://")) {
        (Some(a), Some(b)) => a.min(b),
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => return None,
    };
    let tail = &line[idx..];
    let end = tail
        .char_indices()
        .find(|(i, c)| *i > 0 && (c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '|')))
        .map(|(i, _)| i)
        .unwrap_or(tail.len());
    Some((idx, &tail[..end]))
}

fn last_token(s: &str) -> String {
    s.split_whitespace()
        .last()
        .unwrap_or("")
        .trim_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-'))
        .to_string()
}

fn first_token(s: &str) -> String {
    s.chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '_' || *c == '-')
        .collect()
}

fn strip_busy_words(s: &str) -> String {
    let mut out = s.to_string();
    for w in ["busy", "ocupado", "ocupada", "in use", "en uso"] {
        let mut next = String::new();
        let lower = out.to_lowercase();
        let mut start = 0;
        while let Some(pos) = lower[start..].find(w) {
            let abs = start + pos;
            next.push_str(&out[start..abs]);
            start = abs + w.len();
        }
        next.push_str(&out[start..]);
        out = next;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Primera pestaña que apunta a WhatsApp Web; prefiere una que no esté ocupada.
pub fn pick_wa_tab(tabs: &[Tab], host: &str) -> Option<Tab> {
    let needle = host.to_lowercase();
    let hits: Vec<&Tab> = tabs
        .iter()
        .filter(|t| t.url.to_lowercase().contains(&needle))
        .collect();
    hits.iter()
        .find(|t| !t.busy)
        .map(|t| (*t).clone())
        .or_else(|| hits.first().map(|t| (*t).clone()))
}

/// Texto legible de las coincidencias de búsqueda (`response_format: concise`).
pub fn format_search_text(result: &Value) -> String {
    let Some(hits) = result.get("coincidencias").and_then(Value::as_array) else {
        return String::new();
    };
    let total = result
        .get("total")
        .and_then(Value::as_u64)
        .unwrap_or(hits.len() as u64);
    let consulta = result.get("consulta").and_then(Value::as_str).unwrap_or("");
    let mut out = format!("{total} coincidencia(s) para \"{consulta}\":");
    let clean = |v: Option<&Value>| {
        v.and_then(Value::as_str)
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default()
    };
    for (i, h) in hits.iter().enumerate() {
        let texto = clean(h.get("texto"));
        let antes = clean(h.get("antes"));
        let despues = clean(h.get("despues"));
        out.push_str(&format!("\n{}. {}", i + 1, texto));
        if !antes.is_empty() {
            out.push_str(&format!("\n   …{antes}"));
        }
        if !despues.is_empty() {
            out.push_str(&format!("\n   {despues}…"));
        }
    }
    out
}

// --- Ayudas para generar scripts de Playwright ---

/// Selector CSS por etiquetas ES/EN de una clave de i18n (`aria-label` o `title`).
pub fn aria_selector(key: &str) -> String {
    let labels = crate::i18n::labels(key, None).unwrap_or_default();
    labels
        .iter()
        .flat_map(|l| {
            let escaped = l.replace('\\', "\\\\").replace('"', "\\\"");
            [
                format!("[aria-label*=\"{}\"]", escaped),
                format!("[title*=\"{}\"]", escaped),
            ]
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Prefijo común: helper `__sleep` y recuperación del aviso "WhatsApp abierto en otra ventana".
pub fn js_prelude() -> &'static str {
    r#"
const __sleep = (ms) => (page.waitForTimeout ? page.waitForTimeout(ms) : page.evaluate((m) => new Promise(r => setTimeout(r, m)), ms));
async function __useHere() {
  for (const name of [/Usar aquí/i, /Use here/i]) {
    const b = page.getByRole('button', { name }).first();
    if (await b.isVisible().catch(() => false)) { await b.click().catch(() => {}); await __sleep(1200); return true; }
  }
  return false;
}
await __useHere();
// Los saltos de línea van con Shift+Enter: un Enter suelto enviaría el mensaje a medias.
async function __type(text) {
  const lines = String(text).split(/\r\n|\r|\n/);
  for (let i = 0; i < lines.length; i++) {
    if (i) await page.keyboard.press('Shift+Enter');
    if (lines[i]) await page.keyboard.insertText(lines[i]);
  }
}
// ¿El chat muestra el texto? Sin contar espacios ni saltos, que cambian al pintarse.
const __shows = (text) => page.evaluate((t) => {
  const flat = (s) => String(s || '').replace(/\s+/g, '');
  return flat((document.querySelector('#main') || {}).innerText).includes(flat(t));
}, text);
"#
}

/// Elige literal ES/EN: `__pick('Responder', 'Reply')` -> RegExp.
pub fn js_pick() -> &'static str {
    "const __pick = (es, en) => new RegExp(es + '|' + en, 'i');"
}

/// Copia literal de `sameRecipient` de lib.js (lo comprueba tests/recipients.test.js):
/// se ejecuta dentro de la página de WhatsApp Web.
const SAME_RECIPIENT_JS: &str = r#"function sameRecipient(name, target) {
  const words = (s) => String(s || '').normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim();
  const t = String(target || '').trim().replace(/^@+/, '');
  const a = words(name), b = words(t);
  if (!a || !b) return t !== '' && String(name || '').trim() === t;
  if (a === b) return true;
  const x = a.replace(/ /g, ''), y = b.replace(/ /g, '');
  const phone = /^[0-9]{8,}$/;
  return phone.test(x) && phone.test(y) && (x.endsWith(y) || y.endsWith(x));
}"#;

/// Abre el chat `to` y verifica que el destinatario sea el correcto.
pub fn js_open_chat(to: &str) -> String {
    let tpl = r#"
const to = __TO__;
const __useHereBtn = page.getByRole('button', { name: /Usar aquí|Use here/i }).first();
if (await __useHereBtn.isVisible().catch(() => false)) {
  await __useHereBtn.click().catch(() => {});
  if (page.waitForTimeout) await page.waitForTimeout(1200); else await page.evaluate(() => new Promise(r => setTimeout(r, 1200)));
}
let search = page.locator('input[aria-label*="Buscar"], input[aria-label*="Search"]').first();
if (!(await search.isVisible().catch(() => false))) {
  await page.reload({ waitUntil: 'domcontentloaded' });
  search = page.locator('input[aria-label*="Buscar"], input[aria-label*="Search"]').first();
}
await search.waitFor({ timeout: 30000 });
await search.fill(to.replace(/^@/, ''));
await page.evaluate(() => new Promise(r => setTimeout(r, 700)));
// Solo vale el nombre exacto: abrir "Mariana" al pedir "Ana" enviaría a otra persona.
const __same = __SAME__;
let __found = { ok: false, vistos: [] };
for (let i = 0; i < 16 && !__found.ok; i++) {
  if (i) await page.evaluate(() => new Promise(r => setTimeout(r, 500)));
  __found = await page.evaluate((t) => {
    const same = __SAME__;
    const titles = (r) => [(r.querySelector('span[title]') || {}).title, (r.innerText || '').trim().split('\n')[0]].filter(Boolean);
    const rows = [...document.querySelectorAll('[role="row"]')];
    const row = rows.find(r => titles(r).some(n => same(n, t)));
    if (row) row.setAttribute('data-wa-target', '1');
    return { ok: !!row, vistos: rows.slice(0, 5).map(r => titles(r)[0]).filter(Boolean) };
  }, to);
}
if (!__found.ok) throw new Error('No se encontró el chat de ' + to + ' con ese nombre exacto. Aparecen: ' + (__found.vistos.join(', ') || 'ninguno') + '. Usa el nombre completo.');
await page.locator('[data-wa-target="1"]').click();
await page.evaluate(() => { const e = document.querySelector('[data-wa-target="1"]'); if (e) e.removeAttribute('data-wa-target'); });
const box = page.locator('footer [contenteditable="true"], footer [role="textbox"]').first();
await box.waitFor({ timeout: 20000 });
// Tras el clic puede verse aún el chat anterior: se espera a que la caja o la cabecera
// nombren al destinatario, y si no lo hacen no se sigue.
let label = '';
let ok = false;
for (let i = 0; i < 20 && !ok; i++) {
  if (i) await page.evaluate(() => new Promise(r => setTimeout(r, 400)));
  label = await box.getAttribute('aria-label') || '';
  const header = await page.evaluate(() => {
    const h = document.querySelector('#main header');
    if (!h) return [];
    return [...[...h.querySelectorAll('span[title]')].map(e => e.title), (h.innerText || '').trim().split('\n')[0]];
  });
  const named = label.replace(/^(type a message|escrib(e|ir) un mensaje)\s*((to|a|para)\s+)?/i, '');
  ok = [named, ...header].some(n => __same(n, to));
}
if (!ok) throw new Error('El chat abierto no parece ser ' + to + ' (caja: ' + label + ')');
"#;
    render_template(
        tpl,
        &[("TO", js_str(to)), ("SAME", SAME_RECIPIENT_JS.to_string())],
    )
}

/// Busca `query` dentro del chat con el buscador interno y devuelve las coincidencias.
pub fn script_search_messages(to: &str, query: &str, limit: i64) -> String {
    let tpl = r#"
await __sleep(600);
const searchBtn = page.locator('#main header [data-testid="chat-search"], #main header span[data-icon="search"], #main header [aria-label*="Buscar"], #main header [aria-label*="Search"]').first();
await searchBtn.click({ timeout: 10000 });
await __sleep(600);
const input = page.locator('#main header input, #main input[type="text"], #main [contenteditable="true"]').first();
await input.fill(__QUERY__);
await __sleep(900);
const searchResult = await page.evaluate(({ q, limit }) => {
  const clean = (s) => (s || '').replace(/\n+/g, ' ').trim();
  const rows = [...document.querySelectorAll('#main [role="row"]')].map(r => clean(r.innerText)).filter(Boolean);
  const needle = q.toLowerCase();
  const hits = [];
  rows.forEach((t, i) => {
    if (t.toLowerCase().includes(needle)) hits.push({ texto: t.slice(0, 400), antes: (rows[i - 1] || '').slice(0, 200), despues: (rows[i + 1] || '').slice(0, 200) });
  });
  return { consulta: q, total: hits.length, coincidencias: hits.slice(0, limit) };
}, { q: __QUERY__, limit: __LIMIT__ });
await page.keyboard.press('Escape').catch(() => {});
console.log(JSON.stringify(searchResult, null, 1));
"#;
    format!(
        "{}{}{}",
        js_prelude(),
        js_open_chat(to),
        render_template(
            tpl,
            &[("QUERY", js_str(query)), ("LIMIT", limit.to_string()),]
        )
    )
}

/// Responde citando un mensaje (el último entrante si no se da `quote`).
pub fn script_reply(to: &str, text: &str, quote: &str, dry: bool) -> String {
    let final_step = if dry {
        r#"await page.keyboard.press('Control+A');
await page.keyboard.press('Backspace');
await page.keyboard.press('Escape');
console.log('DryRun: respuesta citada escrita y descartada.');"#
    } else {
        r#"await page.keyboard.press('Enter');
await __sleep(900);
const verifiedOk = await __shows(__TEXT__);
if (!verifiedOk) throw new Error('[pudo enviarse] Respuesta enviada pero no verificada en pantalla');
console.log('Respuesta enviada a ' + __TO__);"#
    };
    let tpl = r#"
let quote = __QUOTE__;
if (!quote) {
  quote = await page.evaluate(() => {
    const rows = [...document.querySelectorAll('#main [role="row"]')].filter(r => /message-in/.test(String(r.className)) || r.querySelector('.message-in'));
    const last = rows[rows.length - 1];
    return last ? (last.innerText || '').replace(/\n+/g, ' ').trim().slice(0, 120) : '';
  });
}
if (!quote) throw new Error('No hay mensaje al que responder');
const target = page.locator('#main [role="row"]').filter({ hasText: quote }).last();
await target.hover();
const menu = target.locator('[aria-label*="Menú"], [aria-label*="Menu"], [data-testid="msg-menu"], span[data-icon="down-context"]').first();
await menu.click({ timeout: 10000 });
await __sleep(500);
const replyItem = page.locator('[role="menuitem"], li, button').filter({ hasText: __pick('Responder', 'Reply') }).first();
await replyItem.click();
await __sleep(500);
const composeBox = page.locator('footer [contenteditable="true"], footer [role="textbox"]').first();
await composeBox.click();
await __type(__TEXT__);
__FINAL__
"#;
    format!(
        "{}{}{}{}",
        js_prelude(),
        js_pick(),
        js_open_chat(to),
        render_template(
            tpl,
            &[
                ("QUOTE", js_str(quote)),
                ("TEXT", js_str(text)),
                ("TO", js_str(to)),
                ("FINAL", final_step.to_string()),
            ]
        )
    )
}

/// Abre el chat y pulsa menú → "Marcar como leído" si existe.
pub fn script_mark_read(to: &str) -> String {
    let tpl = r#"
await __sleep(600);
let resultado = 'El chat quedó marcado como leído al abrirlo (comportamiento normal de WhatsApp Web).';
const menu = page.locator('#main header [aria-label*="Menú"], #main header [aria-label*="Menu"], #main header [data-testid="menu"]').first();
if (await menu.isVisible().catch(() => false)) {
  await menu.click();
  await __sleep(600);
  const item = page.locator('[role="menuitem"], li, button').filter({ hasText: __pick('Marcar como leído', 'Mark as read') }).first();
  if (await item.isVisible().catch(() => false)) { await item.click(); resultado = 'Marcado como leído desde el menú del chat.'; }
  else { await page.keyboard.press('Escape').catch(() => {}); }
}
console.log(resultado);
"#;
    format!("{}{}{}{}", js_prelude(), js_pick(), js_open_chat(to), tpl)
}

/// Pulsa el botón de descarga del último mensaje con media (o del que coincida con `match`).
pub fn script_download_media(to: &str, match_text: &str, last: i64) -> String {
    let tpl = r#"
await __sleep(600);
const DL = '[data-testid="media-download"], [aria-label*="Descargar"], [aria-label*="Download"]';
let target = page.locator('#main [role="row"] ' + DL).last();
if (__MATCH__) {
  const row = page.locator('#main [role="row"]').filter({ hasText: __MATCH__ }).last();
  await row.hover().catch(() => {});
  target = row.locator(DL).first();
}
if (!(await target.isVisible().catch(() => false))) {
  const rows = page.locator('#main [role="row"]');
  const count = await rows.count();
  const start = Math.max(0, count - __LAST__);
  for (let i = count - 1; i >= start; i--) {
    const row = rows.nth(i);
    await row.hover().catch(() => {});
    const btn = row.locator(DL).first();
    if (await btn.isVisible().catch(() => false)) { target = btn; break; }
  }
}
const count = await page.locator(DL).count();
if (!count) throw new Error('No hay media descargable en el chat abierto');
await target.hover().catch(() => {});
const ariaLabel = await target.getAttribute('aria-label').catch(() => null);
await target.click({ timeout: 10000 });
console.log('Descarga iniciada' + (ariaLabel ? ' (' + ariaLabel + ')' : '') + '. Botones de descarga en el chat: ' + count);
"#;
    format!("{}{}", js_prelude(), js_open_chat(to))
        + &render_template(
            tpl,
            &[("MATCH", js_str(match_text)), ("LAST", last.to_string())],
        )
}

/// Últimos `last` mensajes del chat por campos; con `since`/`until` (AAAA-MM-DD) sube por el
/// historial y devuelve solo los de esas fechas.
pub fn script_read_chat(to: &str, last: i64, since: &str, until: &str) -> String {
    let tpl = r#"
await __sleep(900);
const __since = __SINCE__, __until = __UNTIL__;
const __read = () => page.evaluate(() => {
  // El orden día/mes depende del idioma de WhatsApp; un número mayor que 12 lo aclara.
  const lang = document.documentElement.lang || navigator.language;
  const parts = new Intl.DateTimeFormat(lang).formatToParts(new Date(2000, 0, 2)).map(p => p.type);
  let dayFirst = parts.indexOf('day') < parts.indexOf('month');
  const els = [...document.querySelectorAll('#main .copyable-text[data-pre-plain-text]')];
  const pres = els.map(e => (e.getAttribute('data-pre-plain-text') || '').match(/^\[([^\],]+),\s*([^\]]+)\]\s*(.*?):?\s*$/));
  for (const p of pres) {
    const n = p ? (p[1] + ' ' + p[2]).match(/(\d{1,2})[\/.-](\d{1,2})[\/.-]\d{2,4}/) : null;
    if (n && +n[1] > 12) dayFirst = true;
    if (n && +n[2] > 12) dayFirst = false;
  }
  return els.map((e, i) => {
    const p = pres[i];
    const both = p ? [p[1], p[2]] : ['', ''];
    const d = both.join(' ').match(/(\d{1,4})[\/.-](\d{1,2})[\/.-](\d{1,4})/);
    let fecha = null;
    if (d) {
      const [y, m, day] = d[1].length === 4 ? [d[1], d[2], d[3]] : dayFirst ? [d[3], d[2], d[1]] : [d[3], d[1], d[2]];
      fecha = (y.length === 2 ? '20' + y : y) + '-' + m.padStart(2, '0') + '-' + day.padStart(2, '0');
    }
    const own = !!e.closest('.message-out');
    const box = e.closest('.message-out, .message-in') || e;
    const icon = [...box.querySelectorAll('[data-icon]')].map(x => x.getAttribute('data-icon')).find(x => /check|msg-time/.test(x)) || '';
    const estado = !own ? null : /dblcheck-ack|read/.test(icon) ? 'leído' : /dblcheck/.test(icon) ? 'entregado' : /check/.test(icon) ? 'enviado' : null;
    return {
      autor: own ? 'yo' : e.closest('.message-in') ? 'contacto' : null,
      nombre: p ? p[3] : null,
      fecha,
      hora: both.find(x => /\d{1,2}:\d{2}/.test(x)) || null,
      texto: (e.innerText || '').replace(/\n+/g, ' ').trim().slice(0, 2000),
      estado
    };
  });
});
let msgs = await __read();
for (let i = 0; __since && i < 25; i++) {
  const oldest = (msgs.find(m => m.fecha) || {}).fecha;
  if (!oldest || oldest < __since) break;
  const before = msgs.length;
  await page.evaluate(() => {
    let e = document.querySelector('#main .copyable-text[data-pre-plain-text]');
    if (e) e.scrollIntoView();
    while (e && !(e.scrollHeight > e.clientHeight + 50 && /auto|scroll/.test(getComputedStyle(e).overflowY))) e = e.parentElement;
    if (e) e.scrollTop = 0;
  });
  await __sleep(1200);
  msgs = await __read();
  if (msgs.length <= before && i > 2) break;
}
if (__since) msgs = msgs.filter(m => m.fecha && m.fecha >= __since);
if (__until) msgs = msgs.filter(m => m.fecha && m.fecha <= __until);
console.log(JSON.stringify(msgs.filter(m => m.texto).slice(-__LAST__)));
"#;
    format!("{}{}", js_prelude(), js_open_chat(to))
        + &render_template(
            tpl,
            &[
                ("SINCE", js_str(since)),
                ("UNTIL", js_str(until)),
                ("LAST", last.to_string()),
            ],
        )
}

/// Clientes cuyo último mensaje es suyo y lleva `days` días o más sin respuesta.
pub fn script_unanswered(days: f64) -> String {
    let tpl = r#"
const res = await page.evaluate(async (days) => {
  const open = (n) => new Promise((res, rej) => { const q = indexedDB.open(n); q.onsuccess = () => res(q.result); q.onerror = () => rej(q.error); });
  const req = (q) => new Promise((res, rej) => { q.onsuccess = () => res(q.result); q.onerror = () => rej(q.error); });
  const db = await open('model-storage');
  const contacts = await req(db.transaction('contact', 'readonly').objectStore('contact').getAll());
  const chats = await req(db.transaction('chat', 'readonly').objectStore('chat').getAll());
  const last = new Map();
  let seen = 0;
  await new Promise((res, rej) => {
    const q = db.transaction('message', 'readonly').objectStore('message').openCursor();
    q.onerror = () => rej(q.error);
    q.onsuccess = () => {
      const c = q.result;
      if (!c) return res();
      // El id es true_/false_ (propio o recibido) + chat + código.
      const id = String((c.value && c.value.id) || c.key);
      const m = id.match(/^(true|false)_([^_]+@(?:c\.us|s\.whatsapp\.net|lid))_/);
      const t = Number(c.value && c.value.t) || 0;
      if (m && t) {
        seen++;
        const old = last.get(m[2]);
        if (!old || t > old.t) last.set(m[2], { t, own: m[1] === 'true' });
      }
      c.continue();
    };
  });
  db.close();
  if (!seen) throw new Error('WhatsApp Web no tiene mensajes guardados en este navegador, o cambió su formato.');
  const names = new Map();
  for (const c of contacts) for (const k of [c.id, c.accountLid, c.phoneNumber]) if (k && (c.name || c.pushname)) names.set(String(k), c.name || c.pushname);
  for (const c of chats) if (c.name) names.set(String(c.id), c.name);
  const now = Date.now() / 1000;
  return [...last].filter(([, m]) => !m.own && now - m.t >= days * 86400).sort((a, b) => a[1].t - b[1].t).slice(0, 200)
    .map(([id, m]) => ({ id, nombre: names.get(id) || null, ultimoMensaje: new Date(m.t * 1000).toISOString(), dias: Math.floor((now - m.t) / 86400) }));
}, __DAYS__);
console.log(JSON.stringify(res, null, 1));
"#;
    render_template(tpl, &[("DAYS", days.to_string())])
}

/// Lee los contactos de la base local de WhatsApp Web y los devuelve en JSON.
pub fn script_export_contacts() -> &'static str {
    r#"
const res = await page.evaluate(async () => {
  const open = (n) => new Promise((res, rej) => { const q = indexedDB.open(n); q.onsuccess = () => res(q.result); q.onerror = () => rej(q.error); });
  const req = (q) => new Promise((res, rej) => { q.onsuccess = () => res(q.result); q.onerror = () => rej(q.error); });
  const db = await open('model-storage');
  const all = await req(db.transaction('contact', 'readonly').objectStore('contact').getAll());
  db.close();
  return all.map(c => ({ id: String(c.id || ''), name: c.name || c.pushname || '', phone: c.phoneNumber || '' }));
});
console.log(JSON.stringify(res));
"#
}

/// Adjunta un archivo (documento) en WhatsApp Web y lo envía o lo descarta.
pub fn script_send_file(
    to: &str,
    file_name: &str,
    mime: &str,
    b64: &str,
    caption: &str,
    dry: bool,
) -> String {
    let final_step = if dry {
        r#"await page.keyboard.press('Escape');
await __sleep(800);
const discard = page.locator('[role="button"], button').filter({ hasText: __pick('Descartar', 'Discard') }).first();
if (await discard.isVisible().catch(() => false)) await discard.click().catch(() => {});
console.log('DryRun: archivo adjuntado y descartado (no enviado).');"#
            .to_string()
    } else {
        r#"const sendBtn = page.locator(__SEND_SEL__).last();
if (await sendBtn.isVisible().catch(() => false)) await sendBtn.click(); else await page.keyboard.press('Enter');
await __sleep(1500);
const verifiedOk = await __shows(__NAME__);
if (!verifiedOk) throw new Error('[pudo enviarse] Adjunto enviado pero no se pudo verificar en pantalla');
console.log('Archivo enviado y verificado a ' + __TO__);"#
            .to_string()
    };
    let tpl = r#"
const FILE = { name: __NAME__, mimeType: __MIME__, data: __DATA__ };
const payload = (() => {
  try { if (typeof Buffer !== 'undefined') return { name: FILE.name, mimeType: FILE.mimeType, buffer: Buffer.from(FILE.data, 'base64') }; } catch (e) {}
  return FILE;
})();
const attach = page.locator(__ATTACH_SEL__).first();
await attach.waitFor({ timeout: 20000 });
const chooserPromise = (typeof page.waitForEvent === 'function')
  ? page.waitForEvent('filechooser', { timeout: 15000 }).catch(() => null)
  : Promise.resolve(null);
await attach.click();
const docItem = page.locator('[role="menuitem"], li, button').filter({ hasText: __pick('Documento', 'Document') }).first();
if (await docItem.isVisible().catch(() => false)) await docItem.click();
else await page.getByText(__pick('Documento', 'Document')).first().click();
const chooser = await chooserPromise;
if (chooser && typeof chooser.setFiles === 'function') await chooser.setFiles(payload);
else await page.locator('input[type="file"]').last().setInputFiles(payload);
await __sleep(1500);
if (__CAPTION__) {
  const capBox = page.locator('[contenteditable="true"]').last();
  await capBox.click().catch(() => {});
  await __type(__CAPTION__);
  await __sleep(300);
}
__FINAL__
"#;
    format!("{}{}{}", js_prelude(), js_pick(), js_open_chat(to))
        + &render_template(
            tpl,
            &[
                ("NAME", js_str(file_name)),
                ("MIME", js_str(mime)),
                ("DATA", js_str(b64)),
                ("ATTACH_SEL", js_str(&aria_selector("attach"))),
                ("SEND_SEL", js_str(&aria_selector("send"))),
                ("CAPTION", js_str(caption)),
                ("TO", js_str(to)),
                ("FINAL", final_step),
            ],
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_vectores_rfc4648() {
        let cases: [(&[u8], &str); 7] = [
            (b"", ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"fooba", "Zm9vYmE="),
            (b"foobar", "Zm9vYmFy"),
        ];
        for (input, expected) in cases {
            assert_eq!(base64_encode(input), expected);
        }
        assert_eq!(base64_encode(&[0, 0, 0]), "AAAA");
        assert_eq!(base64_encode(&[0xFF, 0xFE, 0xFD]), "//79");
    }

    #[test]
    fn render_template_una_sola_pasada() {
        let out = render_template(
            "a __X__ b __Y__ c __Z__",
            &[("X", "1".into()), ("Y", "__X__".into())],
        );
        assert_eq!(out, "a 1 b __X__ c __Z__");
    }

    #[test]
    fn mime_por_extension() {
        assert_eq!(mime_type_for("doc.pdf"), "application/pdf");
        assert_eq!(mime_type_for("foto.JPG"), "image/jpeg");
        assert_eq!(mime_type_for("nota.md"), "text/markdown");
        assert_eq!(mime_type_for("raro.xyz"), "application/octet-stream");
        assert_eq!(mime_type_for("sin-extension"), "application/octet-stream");
    }

    #[test]
    fn parsea_pestanas_json() {
        let tabs = parse_browse_tabs(
            r#"[{"id":"whatsapp-web","url":"https://web.whatsapp.com/","title":"WhatsApp","busy":true},{"tabId":7,"tabUrl":"https://example.com/","state":"busy"}]"#,
        );
        assert_eq!(tabs.len(), 2);
        assert_eq!(tabs[0].id, "whatsapp-web");
        assert!(tabs[0].busy);
        assert_eq!(tabs[1].id, "7");
        assert!(tabs[1].busy);

        let wrapped = parse_browse_tabs(
            r#"{"tabs":[{"chosenId":"x","url":"https://web.whatsapp.com/","title":"WA"}]}"#,
        );
        assert_eq!(wrapped.len(), 1);
        assert_eq!(wrapped[0].id, "x");
        assert!(!wrapped[0].busy);
    }

    #[test]
    fn parsea_pestanas_texto() {
        let text = "id                          url                            title\nwhatsapp-web                https://web.whatsapp.com/       WhatsApp Web\nwork-mail                   https://mail.example.com/      Mail (busy)\n";
        let tabs = parse_browse_tabs(text);
        assert_eq!(tabs.len(), 2);
        assert_eq!(tabs[0].id, "whatsapp-web");
        assert_eq!(tabs[0].url, "https://web.whatsapp.com/");
        assert!(!tabs[0].busy);
        assert_eq!(tabs[1].id, "work-mail");
        assert!(tabs[1].busy, "la marca busy debe detectarse");
        assert!(!tabs[1].title.to_lowercase().contains("busy"));
        assert!(parse_browse_tabs("").is_empty());
        assert!(parse_browse_tabs("sin urls aquí").is_empty());
    }

    #[test]
    fn elige_pestana_wa_prefiriendo_no_ocupada() {
        let tabs = vec![
            Tab {
                id: "a".into(),
                url: "https://web.whatsapp.com/".into(),
                title: String::new(),
                busy: true,
            },
            Tab {
                id: "b".into(),
                url: "https://web.whatsapp.com/".into(),
                title: String::new(),
                busy: false,
            },
            Tab {
                id: "c".into(),
                url: "https://example.com/".into(),
                title: String::new(),
                busy: false,
            },
        ];
        assert_eq!(pick_wa_tab(&tabs, "web.whatsapp.com").unwrap().id, "b");
        let only_busy = vec![Tab {
            id: "a".into(),
            url: "https://web.whatsapp.com/".into(),
            title: String::new(),
            busy: true,
        }];
        assert_eq!(pick_wa_tab(&only_busy, "web.whatsapp.com").unwrap().id, "a");
        assert!(pick_wa_tab(&tabs[2..], "web.whatsapp.com").is_none());
    }

    #[test]
    fn scripts_escapan_texto_del_usuario() {
        let script = script_search_messages("3001112233", "factura \"42\"\n${x}", 20);
        assert!(
            script.contains(r#""factura \"42\"\n${x}""#),
            "texto escapado como literal JS"
        );
        assert!(script.contains("limit: 20"));
        assert!(script.contains("const to = \"3001112233\";"));

        let reply = script_reply("3001112233", "hola ``` __FINAL__", "", true);
        assert!(reply.contains("__pick('Responder', 'Reply')"));
        assert!(reply.contains("DryRun: respuesta citada"));
        assert!(
            reply.contains("hola ``` __FINAL__"),
            "el texto del usuario queda intacto"
        );
    }

    #[test]
    fn script_send_file_incrusta_nombre_mime_y_base64() {
        let script = script_send_file(
            "3001112233",
            "informe.pdf",
            "application/pdf",
            "aG9sYQ==",
            "Adjunto",
            true,
        );
        assert!(script.contains(r#"name: "informe.pdf""#));
        assert!(script.contains(r#"mimeType: "application/pdf""#));
        assert!(script.contains(r#"data: "aG9sYQ==""#));
        assert!(script.contains("Descartar"));
        assert!(script.contains("input[type=\"file\"]"));
        let real = script_send_file("1", "x.txt", "text/plain", "eA==", "", false);
        assert!(real.contains("Archivo enviado y verificado"));
        assert!(!real.contains("Descartar"));
    }

    #[test]
    fn script_download_media_usa_match_y_last() {
        let script = script_download_media("3001112233", "factura", 5);
        assert!(script.contains(r#"hasText: "factura""#));
        assert!(script.contains("count - 5"));
        let sin_match = script_download_media("3001112233", "", 20);
        assert!(sin_match.contains("if (\"\")"));
    }

    #[test]
    fn script_export_contacts_lee_contactos() {
        let s = script_export_contacts();
        assert!(s.contains("objectStore('contact')"));
        assert!(s.contains("phoneNumber"));
    }

    #[test]
    fn formatea_resultado_de_busqueda() {
        let result = serde_json::json!({
            "consulta": "factura",
            "total": 2,
            "coincidencias": [
                { "texto": "factura  42", "antes": "hola", "despues": "ok" },
                { "texto": "la factura", "antes": "", "despues": "" }
            ]
        });
        let out = format_search_text(&result);
        assert!(out.starts_with("2 coincidencia(s) para \"factura\":"));
        assert!(out.contains("1. factura 42"));
        assert!(out.contains("…hola"));
        assert!(out.contains("ok…"));
        assert!(out.contains("2. la factura"));
        assert_eq!(format_search_text(&serde_json::json!({})), "");
    }

    #[test]
    fn scripts_mark_read_y_open_chat() {
        let s = script_mark_read("@Ejemplo1011");
        assert!(s.contains("const to = \"@Ejemplo1011\";"));
        assert!(s.contains("Marcar como leído"));
        assert!(s.contains("__useHere"));
    }
}
