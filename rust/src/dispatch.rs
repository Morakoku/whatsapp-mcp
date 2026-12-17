//! dispatch - ejecución de las herramientas MCP en Rust (app de escritorio y navegador).

use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use crate::campaign::{self, Client, DateTime, HourValue, Options, PlanInput};
use crate::config::Config;
use crate::runners::{self, Registry};
use crate::state::{self, IdemEntry, State};
use crate::util;

pub struct Ctx {
    pub cfg: Config,
    pub state: Arc<Mutex<State>>,
    pub state_error: Option<String>,
    pub reg: Registry,
    /// Serializa los envíos: comprobación de límites → ejecución → registro.
    pub send_lock: Mutex<()>,
    /// Peticiones canceladas por el cliente (para no responder).
    pub cancelled: Arc<Mutex<std::collections::HashSet<String>>>,
    /// Acota cuántas peticiones corren a la vez (cada una puede lanzar subprocesos).
    pub sem: Semaphore,
}

/// Semáforo simple para acotar peticiones concurrentes.
pub struct Semaphore {
    inner: Mutex<usize>,
    cv: std::sync::Condvar,
}

impl Semaphore {
    pub fn new(n: usize) -> Self {
        Semaphore {
            inner: Mutex::new(n),
            cv: std::sync::Condvar::new(),
        }
    }
    pub fn acquire(&self) -> SemGuard<'_> {
        let mut n = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        while *n == 0 {
            n = self.cv.wait(n).unwrap_or_else(|e| e.into_inner());
        }
        *n -= 1;
        SemGuard(self)
    }
}

pub struct SemGuard<'a>(&'a Semaphore);

impl Drop for SemGuard<'_> {
    fn drop(&mut self) {
        let mut n = self.0.inner.lock().unwrap_or_else(|e| e.into_inner());
        *n += 1;
        self.0.cv.notify_one();
    }
}

impl Ctx {
    pub fn new(cfg: Config) -> Self {
        let (st, err) = state::load();
        Ctx {
            cfg,
            state: Arc::new(Mutex::new(st)),
            state_error: err,
            reg: runners::new_registry(),
            send_lock: Mutex::new(()),
            cancelled: Arc::new(Mutex::new(std::collections::HashSet::new())),
            sem: Semaphore::new(4),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ToolOut {
    pub is_error: bool,
    pub text: String,
    pub code: Option<String>,
}

impl ToolOut {
    pub fn ok(text: impl Into<String>) -> Self {
        ToolOut {
            is_error: false,
            text: text.into(),
            code: None,
        }
    }
    pub fn err(text: impl Into<String>) -> Self {
        let (t, code) = util::with_code(&text.into());
        ToolOut {
            is_error: true,
            text: t,
            code: Some(code.to_string()),
        }
    }
    fn from_result(r: Result<String, String>) -> Self {
        match r {
            Ok(t) => ToolOut::ok(t),
            Err(e) => ToolOut::err(e),
        }
    }
}

fn contact_key(to: &str) -> String {
    let n = util::normalize_to(to);
    let digits: String = n.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 6 {
        digits
    } else {
        n.to_lowercase()
    }
}

// --- Reglas de envío ---

fn allowlist_match(allowlist: &[String], key: &str) -> bool {
    if allowlist.is_empty() {
        return true;
    }
    allowlist.iter().any(|x| {
        let kx = contact_key(x);
        if kx == "*" {
            return true;
        }
        if let Some(prefix) = kx.strip_suffix('*') {
            return key.starts_with(prefix);
        }
        kx == key
    })
}

fn check_policy(ctx: &Ctx, to: &str) -> Result<(), String> {
    if let Some(e) = &ctx.state_error {
        return Err(format!("Estado de límites ilegible ({e}). Repara o borra audit/wa-state.json conscientemente antes de enviar."));
    }
    let key = contact_key(to);
    if !allowlist_match(&ctx.cfg.allowlist, &key) {
        return Err(format!(
            "El contacto {to} no está en la lista blanca (wa-config.json → allowlist)."
        ));
    }
    let now = DateTime::now();
    let today = now.local_day_key();
    let st = ctx
        .state
        .lock()
        .map_err(|_| "Estado bloqueado".to_string())?;
    if let Some(rec) = st.contacts.get(&key) {
        if rec.last_at > 0 {
            let hours = (state::now_ms().saturating_sub(rec.last_at)) as f64 / 3_600_000.0;
            if hours < ctx.cfg.cooldown_hours_per_contact {
                return Err(format!(
                    "Cooldown activo para {to}: espera {:.1} h más (o usa dryRun).",
                    ctx.cfg.cooldown_hours_per_contact - hours
                ));
            }
        }
        if rec.day == today && rec.count as i64 >= ctx.cfg.daily_limit_per_contact {
            return Err(format!(
                "Límite diario alcanzado para {to} ({} mensajes hoy).",
                ctx.cfg.daily_limit_per_contact
            ));
        }
    }
    if ctx.cfg.quiet_hours.enabled {
        let mins = now.minutes_of_day();
        let start = ctx.cfg.quiet_hours.start * 60;
        let end = ctx.cfg.quiet_hours.end * 60;
        let in_quiet = if start <= end {
            mins >= start && mins < end
        } else {
            mins >= start || mins < end
        };
        if in_quiet {
            return Err(format!(
                "Horario de silencio activo ({}:00–{}:00). Intenta más tarde.",
                ctx.cfg.quiet_hours.start, ctx.cfg.quiet_hours.end
            ));
        }
    }
    Ok(())
}

fn register_send(ctx: &Ctx, to: &str) {
    let key = contact_key(to);
    let today = DateTime::now().local_day_key();
    if let Ok(mut st) = ctx.state.lock() {
        let rec = st.contacts.entry(key).or_default();
        if rec.day != today {
            rec.day = today;
            rec.count = 0;
        }
        rec.last_at = state::now_ms();
        rec.count += 1;
        state::save(&st);
    }
}

fn throttle(ctx: &Ctx) {
    let last = ctx.state.lock().map(|s| s.last_send_at).unwrap_or(0);
    let now = state::now_ms();
    let elapsed = now.saturating_sub(last);
    if elapsed < ctx.cfg.min_send_interval_ms {
        std::thread::sleep(Duration::from_millis(
            ctx.cfg.min_send_interval_ms - elapsed,
        ));
    }
    if let Ok(mut st) = ctx.state.lock() {
        st.last_send_at = state::now_ms();
        state::save(&st);
    }
}

const IDEM_OK_MS: u64 = 24 * 3600 * 1000;
const IDEM_ERR_MS: u64 = 10 * 60 * 1000;
const IDEM_PENDING_MS: u64 = 5 * 60 * 1000;

fn idem_lookup(ctx: &Ctx, key: &str) -> Option<IdemEntry> {
    if key.is_empty() {
        return None;
    }
    let st = ctx.state.lock().ok()?;
    let e = st.idem.get(key)?.clone();
    let ttl = if e.pending {
        IDEM_PENDING_MS
    } else if e.is_error {
        IDEM_ERR_MS
    } else {
        IDEM_OK_MS
    };
    if state::now_ms().saturating_sub(e.ts) < ttl {
        Some(e)
    } else {
        None
    }
}

fn idem_reserve(ctx: &Ctx, key: &str) {
    if key.is_empty() {
        return;
    }
    if let Ok(mut st) = ctx.state.lock() {
        st.idem.insert(
            key.to_string(),
            IdemEntry {
                ts: state::now_ms(),
                is_error: false,
                text: String::new(),
                pending: true,
            },
        );
        state::save(&st);
    }
}

fn idem_store(ctx: &Ctx, key: &str, out: &ToolOut) {
    if key.is_empty() {
        return;
    }
    if let Ok(mut st) = ctx.state.lock() {
        st.idem.insert(
            key.to_string(),
            IdemEntry {
                ts: state::now_ms(),
                is_error: out.is_error,
                text: util::truncate(&out.text, 2000),
                pending: false,
            },
        );
        // Poda: expiradas y luego las más antiguas.
        let now = state::now_ms();
        let expired: Vec<String> = st
            .idem
            .iter()
            .filter(|(_, e)| {
                let ttl = if e.pending {
                    IDEM_PENDING_MS
                } else if e.is_error {
                    IDEM_ERR_MS
                } else {
                    IDEM_OK_MS
                };
                now.saturating_sub(e.ts) >= ttl
            })
            .map(|(k, _)| k.clone())
            .collect();
        for k in expired {
            st.idem.remove(&k);
        }
        if st.idem.len() > 500 {
            let mut entries: Vec<(String, u64)> =
                st.idem.iter().map(|(k, e)| (k.clone(), e.ts)).collect();
            entries.sort_by_key(|(_, ts)| *ts);
            for (k, _) in entries.into_iter().take(st.idem.len() - 500) {
                st.idem.remove(&k);
            }
        }
        state::save(&st);
    }
}

static AUDIT_LOCK: Mutex<()> = Mutex::new(());

fn audit(ctx: &Ctx, entry: Value) {
    use std::io::Write;
    let _guard = AUDIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = state::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("whatsapp-mcp-audit.jsonl");
    // Rotación según wa-config.json (audit.maxBytes / keepFiles)
    if let Ok(md) = std::fs::metadata(&file) {
        if md.len() > ctx.cfg.audit.max_bytes {
            for i in (1..ctx.cfg.audit.keep_files).rev() {
                let from = file.with_extension(format!("jsonl.{i}"));
                let to = file.with_extension(format!("jsonl.{}", i + 1));
                let _ = std::fs::rename(&from, &to);
            }
            let _ = std::fs::rename(&file, file.with_extension("jsonl.1"));
        }
    }
    let mut obj = entry;
    if let Some(o) = obj.as_object_mut() {
        o.insert("ts".to_string(), json!(DateTime::now().to_iso_utc()));
    }
    if let Ok(line) = serde_json::to_string(&obj) {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file)
        {
            let _ = writeln!(f, "{}", line);
        }
    }
}

// --- Ejecutores ---

fn run_wa(ctx: &Ctx, args: &[&str], key: &str) -> Result<String, String> {
    let ps1 = runners::wa_ps1_path()
        .ok_or("No se encontró wa.ps1 (debe estar en el directorio de trabajo).")?;
    let mut cmd = Command::new("powershell.exe");
    cmd.arg("-NoProfile")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-File")
        .arg(ps1);
    for a in args {
        cmd.arg(a);
    }
    runners::run(
        cmd,
        Duration::from_millis(ctx.cfg.timeouts.app_ms),
        key,
        &ctx.reg,
    )
}

fn run_browse(ctx: &Ctx, args: &[&str], key: &str) -> Result<String, String> {
    let bin =
        runners::browse_bin().ok_or("CLI browse no encontrado. Instálalo o define BROWSE_BIN.")?;
    let mut cmd = Command::new(bin);
    for a in args {
        cmd.arg(a);
    }
    let out = runners::run(
        cmd,
        Duration::from_millis(ctx.cfg.timeouts.browse_ms),
        key,
        &ctx.reg,
    )?;
    if let Some(i) = out.find("Console:") {
        Ok(out[i + "Console:".len()..].trim().to_string())
    } else {
        Ok(out.trim().to_string())
    }
}

fn ensure_tab(ctx: &Ctx, key: &str) -> Result<(), String> {
    run_browse(
        ctx,
        &[
            "tabs",
            "new",
            "--id",
            "whatsapp-web",
            "--url",
            "https://web.whatsapp.com",
            "--keep-open",
        ],
        key,
    )
    .map(|_| ())
}

fn run_web(ctx: &Ctx, script: &str, key: &str) -> Result<String, String> {
    ensure_tab(ctx, key)?;
    run_browse(
        ctx,
        &["execute", "--tab", "whatsapp-web", "--code", script],
        key,
    )
}

fn js_open_chat(to: &str) -> String {
    let to_json = serde_json::to_string(to).unwrap_or_else(|_| "\"\"".to_string());
    let tpl = r#"
const to = __TO__;
let search = page.locator('input[aria-label*="Buscar"], input[aria-label*="Search"]').first();
if (!(await search.isVisible().catch(() => false))) {
  await page.reload({ waitUntil: 'domcontentloaded' });
  search = page.locator('input[aria-label*="Buscar"], input[aria-label*="Search"]').first();
}
await search.waitFor({ timeout: 30000 });
await search.fill(to);
await page.evaluate(() => new Promise(r => setTimeout(r, 700)));
const found = await page.evaluate((to) => {
  const norm = (s) => (s || '').replace(/\s/g, '').toLowerCase();
  const t = norm(to.replace(/^@/, ''));
  const row = [...document.querySelectorAll('[role="row"]')].find(r => norm(r.innerText).includes(t));
  if (!row) return false;
  row.setAttribute('data-wa-target', '1');
  return true;
}, to);
if (!found) throw new Error('No se encontró el chat de ' + to + ' en los resultados');
await page.locator('[data-wa-target="1"]').click();
await page.evaluate(() => { const e = document.querySelector('[data-wa-target="1"]'); if (e) e.removeAttribute('data-wa-target'); });
const box = page.locator('footer [contenteditable="true"], footer [role="textbox"]').first();
await box.waitFor({ timeout: 20000 });
const label = await box.getAttribute('aria-label') || '';
const token = to.replace(/^@/, '').replace(/\s/g, '');
const labelNorm = label.replace(/\s/g, '');
const digitsTok = token.replace(/\D/g, '');
const ok = labelNorm.toLowerCase().includes(token.toLowerCase()) || (digitsTok.length >= 6 && labelNorm.replace(/\D/g, '').includes(digitsTok));
if (!ok) throw new Error('El chat abierto no parece ser ' + to + ' (caja: ' + label + ')');
"#;
    tpl.replace("__TO__", &to_json)
}

fn script_list_chats() -> &'static str {
    r#"
const res = await page.evaluate(async () => {
  const open = (n) => new Promise((res, rej) => { const q = indexedDB.open(n); q.onsuccess = () => res(q.result); q.onerror = () => rej(q.error); });
  const req = (q) => new Promise((res, rej) => { q.onsuccess = () => res(q.result); q.onerror = () => rej(q.error); });
  const db = await open('model-storage');
  const all = await req(db.transaction('chat', 'readonly').objectStore('chat').getAll());
  const contacts = await req(db.transaction('contact', 'readonly').objectStore('contact').getAll());
  db.close();
  const byId = new Map();
  for (const c of contacts) {
    const nm = c.name || c.pushname || null;
    if (!nm) continue;
    for (const k of [c.id, c.accountLid, c.phoneNumber]) if (k) byId.set(String(k), nm);
  }
  return all.filter(c => (c.t || 0) > 0).sort((a, b) => (b.t || 0) - (a.t || 0)).slice(0, 40)
    .map(c => ({ id: c.id, name: c.name || byId.get(String(c.id)) || null, fecha: new Date((c.t || 0) * 1000).toISOString(), noLeidos: c.unreadCount || 0 }));
});
console.log(JSON.stringify(res, null, 1));
"#
}

fn script_read_chat(to: &str, n: i64) -> String {
    format!(
        "{}{}",
        js_open_chat(to),
        format_args!(
            r#"
if (page.waitForTimeout) {{ await page.waitForTimeout(900); }} else {{ await page.evaluate(() => new Promise(r => setTimeout(r, 900))); }}
const msgs = await page.evaluate((n) => {{
  const els = [...document.querySelectorAll('#main .copyable-text')];
  return els.map(e => ({{ pre: e.getAttribute('data-pre-plain-text') || '', texto: (e.innerText || '').replace(/\n+/g, ' ').trim().slice(0, 500) }})).slice(-n);
}}, {0});
console.log(JSON.stringify(msgs, null, 1));
"#,
            n
        )
    )
}

fn script_send_text(to: &str, text: &str, dry: bool) -> String {
    let text_json = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string());
    let final_step = if dry {
        "await page.keyboard.press('Control+A'); await page.keyboard.press('Backspace'); console.log('DryRun: no enviado.');".to_string()
    } else {
        format!(
            r#"await page.keyboard.press('Enter');
await page.evaluate(() => new Promise(r => setTimeout(r, 900)));
const verified = await page.evaluate((t) => (document.querySelector('#main')?.innerText || '').includes(t), {text_json});
if (!verified) throw new Error('Enviado pero no se pudo verificar el mensaje en pantalla');
console.log('Mensaje enviado y verificado a ' + {to_json});"#,
            text_json = text_json,
            to_json = serde_json::to_string(to).unwrap_or_default()
        )
    };
    format!(
        "{}{}",
        js_open_chat(to),
        format_args!(
            r#"
const compose = page.locator('footer [contenteditable="true"], footer [role="textbox"]').first();
await compose.click();
await page.keyboard.insertText({0});
{1}
"#,
            text_json, final_step
        )
    )
}

// --- Despacho ---

pub fn dispatch(ctx: &Ctx, name: &str, a: &Value, key: &str) -> ToolOut {
    let to = a
        .get("to")
        .and_then(Value::as_str)
        .map(util::normalize_to)
        .unwrap_or_default();
    let needs_to = matches!(
        name,
        "wa_open_chat"
            | "wa_read_chat"
            | "wa_send_text"
            | "wa_send_file"
            | "wa_search_chats"
            | "waweb_read_chat"
            | "waweb_send_text"
    );
    if needs_to && to.is_empty() {
        return ToolOut::err("Falta el parámetro \"to\" (string no vacío). Ejemplo: {\"to\": \"@contacto\"} o {\"to\": \"3000000000\"}.");
    }
    if to.starts_with('-') {
        return ToolOut::err("El parámetro \"to\" no puede empezar por \"-\" (se confundiría con una opción de PowerShell).");
    }
    if a.get("caption")
        .and_then(Value::as_str)
        .map(|c| c.starts_with('-'))
        .unwrap_or(false)
    {
        return ToolOut::err("El parámetro \"caption\" no puede empezar por \"-\" (se confundiría con una opción de PowerShell).");
    }
    let text = a.get("text").and_then(Value::as_str).unwrap_or("");
    if matches!(name, "wa_send_text" | "waweb_send_text") && text.trim().is_empty() {
        return ToolOut::err("Falta el parámetro \"text\" (string no vacío). Ejemplo: {\"to\": \"3000000000\", \"text\": \"Hola\", \"dryRun\": true}");
    }
    let file_path = a.get("path").and_then(Value::as_str).unwrap_or("");
    if name == "wa_send_file" {
        if file_path.trim().is_empty() {
            return ToolOut::err("Falta el parámetro \"path\" (ruta absoluta del archivo).");
        }
        if util::is_forbidden_path(file_path) {
            return ToolOut::err("Las rutas UNC o de dispositivo (\\\\servidor, //servidor, \\\\?\\, \\\\.\\) no están permitidas.");
        }
        if let Err(e) = util::valid_file_path(file_path, 100 * 1024 * 1024) {
            return ToolOut::err(e);
        }
        if !ctx.cfg.allowed_roots.is_empty() {
            let abs = std::path::Path::new(file_path)
                .canonicalize()
                .map(|p| p.to_string_lossy().to_lowercase())
                .unwrap_or_else(|_| file_path.to_lowercase());
            let ok = ctx.cfg.allowed_roots.iter().any(|r| {
                let rr = std::path::Path::new(r)
                    .canonicalize()
                    .map(|p| p.to_string_lossy().to_lowercase())
                    .unwrap_or_else(|_| r.to_lowercase());
                abs == rr
                    || abs.starts_with(&(rr.clone() + std::path::MAIN_SEPARATOR_STR))
                    || abs.starts_with(&(rr + "/"))
            });
            if !ok {
                return ToolOut::err(format!(
                    "La ruta debe estar dentro de una raíz permitida: {}",
                    ctx.cfg.allowed_roots.join(", ")
                ));
            }
        }
    }

    let is_send = matches!(name, "wa_send_text" | "wa_send_file" | "waweb_send_text");
    // Serializa todo el ciclo de envío (límites → ejecución → registro): dos llamadas
    // concurrentes no deben saltarse cooldown, límite diario ni idempotencia.
    let _send_guard = if is_send {
        Some(ctx.send_lock.lock().unwrap_or_else(|e| e.into_inner()))
    } else {
        None
    };
    let dry = a.get("dryRun").and_then(Value::as_bool).unwrap_or(false);
    let confirm = a.get("confirm").and_then(Value::as_bool).unwrap_or(false);
    let idem_key = a
        .get("idempotencyKey")
        .and_then(Value::as_str)
        .unwrap_or("");
    if is_send {
        if !dry && !confirm {
            return ToolOut::err("Envío bloqueado: pasa dryRun:true para revisar sin enviar, o confirm:true para enviar de verdad.");
        }
        if let Some(e) = idem_lookup(ctx, idem_key) {
            let msg = if e.pending {
                format!(
                    "[WA_IDEMPOTENT] Ya hay un envío en curso para idempotencyKey \"{idem_key}\"."
                )
            } else {
                format!(
                    "[WA_IDEMPOTENT] Resultado previo para idempotencyKey \"{idem_key}\": {}",
                    e.text
                )
            };
            return ToolOut {
                is_error: e.is_error || e.pending,
                text: msg,
                code: Some("WA_IDEMPOTENT".to_string()),
            };
        }
    }
    let real_send = is_send && !dry;
    if real_send {
        if let Err(e) = check_policy(ctx, &to) {
            return ToolOut::err(e);
        }
        idem_reserve(ctx, idem_key);
        throttle(ctx);
    }

    let mut out = match name {
        "wa_help" => ToolOut::ok(crate::mcp::instructions()),
        "wa_status" => {
            let app = run_wa(ctx, &["status"], key);
            let br = run_browse(ctx, &["status", "--json"], key);
            let app_err = app.is_err();
            let br_err = br.is_err();
            let txt = format!(
                "APP: {}\nBROWSER: {}",
                app.unwrap_or_else(|e| e),
                br.unwrap_or_else(|e| e)
            );
            if app_err && br_err {
                ToolOut::err(txt)
            } else {
                ToolOut::ok(util::truncate(&txt, 2500))
            }
        }
        "wa_open_app" => ToolOut::from_result(run_wa(ctx, &["openapp"], key)),
        "wa_list_chats" => {
            let limit = util::clamp_int(a.get("limit").and_then(Value::as_i64), 1, 100, 40);
            let offset = a.get("offset").and_then(Value::as_i64).unwrap_or(0).max(0);
            let (ls, os) = (limit.to_string(), offset.to_string());
            ToolOut::from_result(run_wa(
                ctx,
                &["chats", "-Limit", ls.as_str(), "-Offset", os.as_str()],
                key,
            ))
        }
        "wa_search_chats" => {
            ToolOut::from_result(run_wa(ctx, &["search", "-To", to.as_str()], key))
        }
        "wa_open_chat" => ToolOut::from_result(run_wa(ctx, &["open", "-To", to.as_str()], key)),
        "wa_read_chat" => {
            let n = util::clamp_int(a.get("last").and_then(Value::as_i64), 1, 50, 12).to_string();
            ToolOut::from_result(run_wa(
                ctx,
                &["read", "-To", to.as_str(), "-Last", n.as_str()],
                key,
            ))
        }
        "wa_send_text" => {
            let mut argv = vec!["send", "-To", to.as_str(), "-Text", text];
            if dry {
                argv.push("-DryRun");
            }
            ToolOut::from_result(run_wa(ctx, &argv, key))
        }
        "wa_send_file" => {
            let caption = a.get("caption").and_then(Value::as_str).unwrap_or("");
            let mut argv = vec![
                "file",
                "-To",
                to.as_str(),
                "-Path",
                file_path,
                "-Caption",
                caption,
            ];
            if dry {
                argv.push("-DryRun");
            }
            ToolOut::from_result(run_wa(ctx, &argv, key))
        }
        "wa_campaign_plan" => {
            let clients_val = a.get("clients").cloned().unwrap_or(Value::Null);
            if clients_val.as_array().map(|v| v.is_empty()).unwrap_or(true) {
                return ToolOut::err(
                    "Falta \"clients\": envía al menos [{name, contact, lastInboundAt}].",
                );
            }
            let clients: Vec<Client> = match serde_json::from_value(clients_val) {
                Ok(c) => c,
                Err(e) => return ToolOut::err(format!("Clients inválidos: {e}")),
            };
            let mut opts = Options::default();
            if let Some(v) = a.get("template").and_then(Value::as_str) {
                opts.template = v.to_string();
            }
            if let Some(v) = a.get("variants").and_then(Value::as_array) {
                opts.variants = v
                    .iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect();
            }
            if let Some(v) = a.get("cooldownDays").and_then(Value::as_f64) {
                opts.cooldown_days = v.max(0.0);
            }
            if let Some(v) = a.get("maxPerDay").and_then(Value::as_i64) {
                opts.max_per_day = v.clamp(1, 100);
            }
            if let Some(v) = a.get("minGapSeconds").and_then(Value::as_f64) {
                opts.min_gap_seconds = v.max(10.0);
            }
            if let Some(v) = a.get("maxGapSeconds").and_then(Value::as_f64) {
                opts.max_gap_seconds = v.max(opts.min_gap_seconds);
            }
            if let Some(q) = a.get("quietHours") {
                if let Some(v) = q.get("enabled").and_then(Value::as_bool) {
                    opts.quiet_hours.enabled = v;
                }
                if let Some(v) = q.get("start").and_then(Value::as_f64) {
                    opts.quiet_hours.start = HourValue::Number(v);
                }
                if let Some(v) = q.get("end").and_then(Value::as_f64) {
                    opts.quiet_hours.end = HourValue::Number(v);
                }
            }
            let st = campaign::load_state(&state::data_dir().join("campaign-state.json"));
            let plan = campaign::plan_campaign(&PlanInput {
                clients,
                options: opts,
                state: Some(st),
                now: None,
                random: None,
            });
            match serde_json::to_string_pretty(&plan) {
                Ok(s) => ToolOut::ok(s),
                Err(e) => ToolOut::err(e.to_string()),
            }
        }
        "waweb_open" => match ensure_tab(ctx, key) {
            Ok(_) => ToolOut::ok("Pestaña de WhatsApp Web lista."),
            Err(e) => ToolOut::err(e),
        },
        "waweb_list_chats" => ToolOut::from_result(run_web(ctx, script_list_chats(), key)),
        "waweb_read_chat" => {
            let n = util::clamp_int(a.get("last").and_then(Value::as_i64), 1, 50, 12);
            ToolOut::from_result(run_web(ctx, &script_read_chat(&to, n), key))
        }
        "waweb_send_text" => {
            ToolOut::from_result(run_web(ctx, &script_send_text(&to, text, dry), key))
        }
        other => ToolOut::err(format!("Herramienta no implementada en Rust: {other}")),
    };

    // Verificación post-envío (solo app): nunca afecta a la contabilidad del envío.
    if !out.is_error && name == "wa_send_text" && !dry {
        let chk = run_wa(ctx, &["read", "-To", to.as_str(), "-Last", "3"], key);
        let norm = |s: &str| {
            s.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
        };
        let needle: String = norm(text).chars().take(30).collect();
        let verified = chk.map(|t| norm(&t).contains(&needle)).unwrap_or(false);
        out.text.push_str(if verified {
            " (verificado en el chat)"
        } else {
            " (aviso: no se pudo verificar el mensaje en el chat)"
        });
    }

    if real_send && !out.is_error {
        register_send(ctx, &to);
    }
    if is_send && !dry {
        idem_store(ctx, idem_key, &out);
    }
    if is_send {
        audit(
            ctx,
            json!({
                "tool": name,
                "to": to,
                "path": a.get("path"),
                "caption": a.get("caption"),
                "dryRun": dry,
                "text": a.get("text").and_then(Value::as_str).map(|t| util::truncate(t, 500)),
                "isError": out.is_error,
                "output": util::truncate(&out.text, 500),
                "code": out.code
            }),
        );
    }
    out
}

/// Cancela una petición en vuelo (notifications/cancelled).
pub fn cancel_request(ctx: &Ctx, key: &str) {
    if let Ok(mut set) = ctx.cancelled.lock() {
        set.insert(key.to_string());
    }
    runners::cancel(&ctx.reg, key);
}

/// ¿La petición fue cancelada? (consume la marca para que una sola respuesta la vea)
pub fn was_cancelled(ctx: &Ctx, key: &str) -> bool {
    ctx.cancelled
        .lock()
        .map(|mut s| s.remove(key))
        .unwrap_or(false)
}

/// Atajo usado por el manejador MCP.
pub fn id_key(id: &Value) -> String {
    match id {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}
