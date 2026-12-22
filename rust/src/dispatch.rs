//! dispatch - ejecución de las herramientas MCP en Rust (app de escritorio y navegador).

use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use crate::assistant;
use crate::campaign::{self, Client, DateTime, HourValue, Options, PlanInput};
use crate::config::Config;
use crate::humanizer::HumanizeOptions;
use crate::metrics::MetricsLog;
use crate::runners::{self, Registry};
use crate::state::{self, IdemEntry, State};
use crate::uia_app;
use crate::util;
use crate::web;

/// Ejecutor de comandos inyectable: recibe los argumentos y la clave de la
/// petición (para cancelación) y devuelve la salida o un error legible.
/// La implementación real lanza PowerShell/browse; las pruebas usan un fake.
pub type Runner = Arc<dyn Fn(&[&str], &str) -> Result<String, String> + Send + Sync>;

/// Como [`Runner`] pero con contenido para stdin (scripts largos del navegador).
pub type RunnerStdin = Arc<dyn Fn(&[&str], &str, &str) -> Result<String, String> + Send + Sync>;

pub struct Ctx {
    pub cfg: Config,
    pub state: Arc<Mutex<State>>,
    pub state_error: Option<String>,
    pub reg: Registry,
    /// Serializa los envíos: comprobación de límites → ejecución → registro.
    pub send_lock: Mutex<()>,
    /// Una sola operación a la vez sobre la app: otra podría cambiar de chat a mitad
    /// de un envío.
    pub app_lock: Mutex<()>,
    /// Lo mismo para la pestaña de WhatsApp Web.
    pub web_lock: Mutex<()>,
    /// Peticiones canceladas por el cliente (para no responder).
    pub cancelled: Arc<Mutex<std::collections::HashSet<String>>>,
    /// Acota cuántas peticiones corren a la vez (cada una puede lanzar subprocesos).
    pub sem: Semaphore,
    /// Directorio de datos (audit/, wa-state.json, wa-metrics.json).
    pub data_dir: PathBuf,
    /// Ejecutor de comandos de la app (inyectable en pruebas).
    pub runner_wa: Runner,
    /// Ejecutor del CLI del navegador (inyectable en pruebas).
    pub runner_browse: Runner,
    /// Ejecutor del CLI del navegador cuando el script va por stdin.
    pub runner_browse_stdin: RunnerStdin,
    /// Ejecutor de UI Automation nativa de la app (inyectable en pruebas).
    pub runner_uia: Runner,
    /// `WA_FORCE_PS=1`: no intentar UIA nativa, ir directo a PowerShell.
    pub force_ps: bool,
    /// Métricas de uso por herramienta (#49).
    pub metrics: Arc<MetricsLog>,
}

/// Semáforo simple para acotar peticiones concurrentes.
pub struct Semaphore {
    inner: Mutex<usize>,
    cv: std::sync::Condvar,
}

impl Semaphore {
    /// — Requires: `n >= 1` (con 0, `acquire` bloquearía para siempre).
    pub fn new(n: usize) -> Self {
        debug_assert!(n >= 1, "Semaphore::new(0) bloquearía acquire para siempre");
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
        let _before = *n;
        *n -= 1;
        debug_assert_eq!(*n, _before - 1);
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
        let reg = runners::new_registry();
        let data_dir = state::data_dir();
        let metrics = Arc::new(MetricsLog::load(data_dir.join("wa-metrics.json")));

        let app_timeout = Duration::from_millis(cfg.timeouts.app_ms);
        let reg_wa = reg.clone();
        let runner_wa: Runner = Arc::new(move |args, key| {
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
            runners::run(cmd, app_timeout, key, &reg_wa)
        });

        let browse_timeout = Duration::from_millis(cfg.timeouts.browse_ms);
        let reg_browse = reg.clone();
        let runner_browse: Runner = Arc::new(move |args, key| {
            let bin = runners::browse_bin()
                .ok_or("CLI browse no encontrado. Instálalo o define BROWSE_BIN.")?;
            let mut cmd = Command::new(bin);
            for a in args {
                cmd.arg(a);
            }
            runners::run(cmd, browse_timeout, key, &reg_browse)
        });

        let reg_browse_stdin = reg.clone();
        let runner_browse_stdin: RunnerStdin = Arc::new(move |args, input, key| {
            let bin = runners::browse_bin()
                .ok_or("CLI browse no encontrado. Instálalo o define BROWSE_BIN.")?;
            let mut cmd = Command::new(bin);
            for a in args {
                cmd.arg(a);
            }
            runners::run_with_input(cmd, browse_timeout, key, &reg_browse_stdin, Some(input))
        });

        let runner_uia: Runner = Arc::new(|args, _key| uia_run(args));
        let force_ps = uia_app::force_ps();

        Ctx {
            cfg,
            state: Arc::new(Mutex::new(st)),
            state_error: err,
            reg,
            send_lock: Mutex::new(()),
            app_lock: Mutex::new(()),
            web_lock: Mutex::new(()),
            cancelled: Arc::new(Mutex::new(std::collections::HashSet::new())),
            sem: Semaphore::new(4),
            data_dir,
            runner_wa,
            runner_browse,
            runner_browse_stdin,
            runner_uia,
            force_ps,
            metrics,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ToolOut {
    pub is_error: bool,
    pub text: String,
    pub code: Option<String>,
    /// Campos extra que el servidor MCP fusiona en `structuredContent`
    /// (p. ej. `nextCursor` de wa_list_chats).
    pub extra: Option<Value>,
}

impl ToolOut {
    pub fn ok(text: impl Into<String>) -> Self {
        ToolOut {
            is_error: false,
            text: text.into(),
            code: None,
            extra: None,
        }
    }
    pub fn err(text: impl Into<String>) -> Self {
        let (t, code) = util::with_code(&text.into());
        ToolOut {
            is_error: true,
            text: t,
            code: Some(code.to_string()),
            extra: None,
        }
    }
    fn from_result(r: Result<String, String>) -> Self {
        match r {
            Ok(t) => ToolOut::ok(t),
            Err(e) => ToolOut::err(e),
        }
    }
}

/// Clave comparable de contacto: solo dígitos si hay ≥6; si no, texto en minúsculas.
///
/// — Ensures: dos escrituras del mismo número (con +, espacios o formato) dan la
/// misma clave; con ≥6 dígitos la clave es solo dígitos.
fn contact_key(to: &str) -> String {
    let n = util::normalize_to(to);
    let digits: String = n.chars().filter(|c| c.is_ascii_digit()).collect();
    let out = if digits.len() >= 6 {
        digits
    } else {
        n.to_lowercase()
    };
    debug_assert!(
        out.chars().filter(|c| c.is_ascii_digit()).count() < 6
            || out.chars().all(|c| c.is_ascii_digit()),
        "contact_key con ≥6 dígitos debe ser numérica pura"
    );
    out
}

// --- Reglas de envío ---

/// — Requires: `key` es una [`contact_key`] (el llamante la deriva así).
/// — Ensures: lista vacía o entrada `*` → `true`; sufijo `*` → prefijo;
/// en otro caso igualdad exacta de clave.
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

/// Puerta de envío real (nunca para dryRun): estado legible, sin opt-out,
/// allowlist, cooldown, límite diario y horario de silencio.
///
/// — Requires: `to` no vacío y sin `-` inicial (lo valida `dispatch` antes:
/// sin eso, un `-Option` se colaría como argumento de PowerShell).
/// — Ensures: `Ok(())` solo si ninguna regla bloquea; en caso contrario `Err`
/// con el motivo legible.
fn check_policy(ctx: &Ctx, to: &str) -> Result<(), String> {
    debug_assert!(!to.trim().is_empty(), "check_policy sin destinatario");
    debug_assert!(!to.starts_with('-'), "check_policy con destino tipo opción");
    if let Some(e) = &ctx.state_error {
        return Err(format!("Estado de límites ilegible ({e}). Repara o borra audit/wa-state.json conscientemente antes de enviar."));
    }
    if let Some(e) = &ctx.cfg.problem {
        return Err(format!(
            "No se envía nada: {e}. Sin leerlo no se sabe a quién está permitido escribir. Repáralo y reinicia el servidor MCP."
        ));
    }
    if assistant::is_opted_out(&ctx.data_dir.join("wa-optout.json"), to).map_err(|e| {
        format!(
            "No se envía nada: {e}. Repáralo para no escribir a quien pidió no recibir mensajes."
        )
    })? {
        return Err(format!(
            "El contacto {to} está en la lista de opt-out: no se le envían mensajes (revisa wa_optout_list)."
        ));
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

/// — Requires: solo tras un envío real ya ejecutado (lo llama `dispatch`).
/// — Ensures: el contacto queda con `count >= 1` para hoy y `last_at` reciente,
/// que es justo lo que `check_policy` usa para cooldown/límite diario.
fn register_send(ctx: &Ctx, to: &str) {
    let key = contact_key(to);
    let today = DateTime::now().local_day_key();
    if let Ok(mut st) = ctx.state.lock() {
        let rec = st.contacts.entry(key).or_default();
        if rec.day != today {
            rec.day = today.clone();
            rec.count = 0;
        }
        rec.last_at = state::now_ms();
        rec.count += 1;
        debug_assert!(rec.count >= 1 && rec.last_at > 0);
        debug_assert_eq!(rec.day, today);
        state::save_to(&ctx.data_dir, &st);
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
        state::save_to(&ctx.data_dir, &st);
    }
}

const IDEM_OK_MS: u64 = 24 * 3600 * 1000;
const IDEM_ERR_MS: u64 = 10 * 60 * 1000;
const IDEM_PENDING_MS: u64 = 5 * 60 * 1000;

/// — Ensures: clave vacía → `None`; si devuelve `Some`, la entrada está dentro
/// de su TTL (pendiente 5 min, error 10 min, éxito 24 h) y no debe reenviarse.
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
        debug_assert!(state::now_ms().saturating_sub(e.ts) < ttl);
        Some(e)
    } else {
        None
    }
}

/// Marca la clave como en curso ANTES de ejecutar el envío (anti-duplicado si
/// el proceso muere a mitad): un reintento concurrente ve `pending` y aborta.
///
/// — Ensures: con clave no vacía, `idem[key].pending == true` recién guardado.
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
        debug_assert!(st.idem.get(key).map(|e| e.pending).unwrap_or(false));
        state::save_to(&ctx.data_dir, &st);
    }
}

/// — Ensures: guarda el resultado (texto truncado a 2000) ya no-pendiente y poda
/// expiradas; el total de claves nunca supera 500 tras la poda.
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
        debug_assert!(st.idem.len() <= 500, "idem_store no podó al tope de 500");
        debug_assert!(st.idem.get(key).map(|e| !e.pending).unwrap_or(false));
        state::save_to(&ctx.data_dir, &st);
    }
}

static AUDIT_LOCK: Mutex<()> = Mutex::new(());

fn audit(ctx: &Ctx, entry: Value) {
    use std::io::Write;
    let _guard = AUDIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = ctx.data_dir.clone();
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
    // privacyMode (#63): nunca dejar el número completo del contacto en disco.
    if ctx.cfg.privacy_mode {
        if let Some(o) = obj.as_object_mut() {
            for field in ["to", "target"] {
                if let Some(contact) = o.get(field).and_then(Value::as_str) {
                    let masked = util::mask_contact(contact);
                    o.insert(field.to_string(), json!(masked));
                }
            }
        }
    }
    if let Some(o) = obj.as_object_mut() {
        o.insert("ts".to_string(), json!(DateTime::now().to_iso_utc()));
    }
    if let Ok(line) = serde_json::to_string(&obj) {
        // audit.encrypt: cada línea va cifrada con DPAPI del usuario (base64).
        // Si el cifrado falla, no se escribe nada en claro.
        let line = if ctx.cfg.audit.encrypt {
            match crate::audit_crypto::encrypt_line(&line) {
                Ok(enc) => enc,
                Err(_) => return,
            }
        } else {
            line
        };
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

/// Cuánto se espera a que otro proceso de whatsapp-mcp termine con WhatsApp.
const UI_BUSY_TIMEOUT: Duration = Duration::from_secs(180);

/// Ejecuta `f` con uso exclusivo de un canal. El `Mutex` ordena las peticiones de este
/// proceso; el archivo bloqueado, las de otros (dos agentes abiertos a la vez). El
/// sistema libera el archivo aunque el proceso muera.
fn exclusive<T>(
    ctx: &Ctx,
    lock: &Mutex<()>,
    file: &str,
    key: &str,
    f: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let _turn = lock.lock().unwrap_or_else(|e| e.into_inner());
    let _ = std::fs::create_dir_all(&ctx.data_dir);
    let path = ctx.data_dir.join(file);
    let shared = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| format!("No se pudo escribir {}: {e}", path.display()))?;
    let deadline = std::time::Instant::now() + UI_BUSY_TIMEOUT;
    while let Err(e) = shared.try_lock() {
        if let std::fs::TryLockError::Error(e) = e {
            return Err(format!("No se pudo reservar WhatsApp: {e}"));
        }
        if std::time::Instant::now() >= deadline {
            return Err("Timeout: otro agente está usando WhatsApp.".to_string());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Pudo cancelarse mientras esperaba su turno: que no envíe a destiempo.
    let is_cancelled = ctx
        .cancelled
        .lock()
        .map(|set| set.contains(key))
        .unwrap_or(false);
    if is_cancelled {
        return Err("Petición cancelada antes de ejecutarse.".to_string());
    }
    f()
}

fn run_wa(ctx: &Ctx, args: &[&str], key: &str) -> Result<String, String> {
    exclusive(ctx, &ctx.app_lock, "wa-app.lock", key, || {
        (ctx.runner_wa)(args, key)
    })
}

fn run_uia(ctx: &Ctx, args: &[&str], key: &str) -> Result<String, String> {
    exclusive(ctx, &ctx.app_lock, "wa-app.lock", key, || {
        (ctx.runner_uia)(args, key)
    })
}

/// Operación de UI Automation nativa: open/read/send sobre la app de WhatsApp.
fn uia_run(args: &[&str]) -> Result<String, String> {
    let app = uia_app::WaApp::new()?;
    match args.first().copied().unwrap_or("") {
        "open" => {
            let to = args.get(1).ok_or("Falta el contacto.")?;
            let box_name = app.open_chat(to)?;
            Ok(format!("Chat abierto (UIA): {to} (caja: {box_name})"))
        }
        "read" => {
            let to = args.get(1).ok_or("Falta el contacto.")?;
            let last: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(12);
            let scroll: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
            app.read_chat(to, last, scroll)
        }
        "chats" => {
            let limit: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(40);
            let offset: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            app.list_chats(limit, offset)
        }
        "search" => {
            let query = args.get(1).ok_or("Falta el texto a buscar.")?;
            app.search_chats(query)
        }
        "openapp" => app.open_app(),
        "status" => app.status(),
        "downloadmedia" => {
            let to = args.get(1).ok_or("Falta el contacto.")?;
            app.download_media(to)
        }
        "send" => {
            let to = args.get(1).ok_or("Falta el contacto.")?;
            let text = args.get(2).ok_or("Falta el texto.")?;
            let dry = args.get(3).copied() == Some("dry");
            app.send_text(to, text, dry)
        }
        "markread" => {
            let to = args.get(1).ok_or("Falta el contacto.")?;
            app.mark_read(to)
        }
        "groupinfo" => {
            let to = args.get(1).ok_or("Falta el contacto.")?;
            app.group_info(to)
        }
        "searchchat" => {
            let to = args.get(1).ok_or("Falta el contacto.")?;
            let query = args.get(2).ok_or("Falta el texto a buscar.")?;
            let limit: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(20);
            app.search_in_chat(to, query, limit)
        }
        "reply" => {
            let to = args.get(1).ok_or("Falta el contacto.")?;
            let text = args.get(2).ok_or("Falta el texto.")?;
            let dry = args.get(3).copied() == Some("dry");
            app.reply(to, text, dry)
        }
        "forward" => {
            let to = args.get(1).ok_or("Falta el contacto.")?;
            let target = args.get(2).ok_or("Falta el chat destino.")?;
            let dry = args.get(3).copied() == Some("dry");
            app.forward(to, target, dry)
        }
        "delete" => {
            let to = args.get(1).ok_or("Falta el contacto.")?;
            let dry = args.get(2).copied() == Some("dry");
            app.delete_message(to, dry)
        }
        op => Err(format!("Operación UIA desconocida: {op}")),
    }
}

/// Envío de texto por la app: UIA nativa primero y PowerShell de respaldo.
/// Un error que pudo haber enviado ya no se reintenta por la otra vía.
fn app_send(ctx: &Ctx, to: &str, text: &str, dry: bool, key: &str) -> ToolOut {
    let mut argv = vec!["send", "-To", to, "-Text", text];
    if dry {
        argv.push("-DryRun");
    }
    if !ctx.force_ps {
        let mode = if dry { "dry" } else { "real" };
        match run_uia(ctx, &["send", to, text, mode], key) {
            Ok(t) => return ToolOut::ok(t),
            // El mensaje pudo salir: no reenviar por la otra vía.
            Err(e) if e.starts_with(uia_app::MAYBE_SENT_PREFIX) => return ToolOut::err(e),
            Err(_) => {}
        }
    }
    ToolOut::from_result(run_wa(ctx, &argv, key))
}

/// Ejecuta la vía nativa y, si falla antes de completar, cae a PowerShell.
fn native_or_ps(ctx: &Ctx, uia_args: &[&str], wa_args: &[&str], key: &str) -> ToolOut {
    if !ctx.force_ps {
        match run_uia(ctx, uia_args, key) {
            Ok(t) => return ToolOut::ok(t),
            Err(e) if e.starts_with(uia_app::MAYBE_SENT_PREFIX) => return ToolOut::err(e),
            Err(uia_err) => {
                return match run_wa(ctx, wa_args, key) {
                    Ok(t) => ToolOut::ok(format!(
                        "{t}\n(Aviso: UIA nativa falló ({uia_err}); se usó PowerShell.)"
                    )),
                    Err(ps_err) => ToolOut::err(format!("UIA: {uia_err}\nPowerShell: {ps_err}")),
                }
            }
        }
    }
    ToolOut::from_result(run_wa(ctx, wa_args, key))
}

fn strip_console(out: String) -> String {
    if let Some(i) = out.find("Console:") {
        out[i + "Console:".len()..].trim().to_string()
    } else {
        out.trim().to_string()
    }
}

fn run_browse(ctx: &Ctx, args: &[&str], key: &str) -> Result<String, String> {
    (ctx.runner_browse)(args, key).map(strip_console)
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
    exclusive(ctx, &ctx.web_lock, "wa-web.lock", key, || {
        run_web_script(ctx, script, key)
    })
}

fn run_web_script(ctx: &Ctx, script: &str, key: &str) -> Result<String, String> {
    ensure_tab(ctx, key)?;
    if script.len() > 16000 {
        // Límite de línea de comandos de Windows: el script grande va por stdin.
        (ctx.runner_browse_stdin)(
            &["execute", "--tab", "whatsapp-web", "--file", "-"],
            script,
            key,
        )
        .map(strip_console)
    } else {
        run_browse(
            ctx,
            &["execute", "--tab", "whatsapp-web", "--code", script],
            key,
        )
    }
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

fn script_read_chat(to: &str, n: i64, concise: bool) -> String {
    let render = if concise {
        "console.log(msgs.map(m => m.texto).filter(t => t).join('\\n'));"
    } else {
        "console.log(JSON.stringify(msgs, null, 1));"
    };
    format!(
        "{}{}",
        web::js_open_chat(to),
        format_args!(
            r#"
if (page.waitForTimeout) {{ await page.waitForTimeout(900); }} else {{ await page.evaluate(() => new Promise(r => setTimeout(r, 900))); }}
const msgs = await page.evaluate((n) => {{
  const els = [...document.querySelectorAll('#main .copyable-text')];
  return els.map(e => ({{ pre: e.getAttribute('data-pre-plain-text') || '', texto: (e.innerText || '').replace(/\n+/g, ' ').trim().slice(0, 500) }})).slice(-n);
}}, {0});
{1}
"#,
            n, render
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
        web::js_open_chat(to),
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

// --- Paginación por cursor (#39) ---

/// Cursor opaco: el offset codificado (no se promete estabilidad del formato).
///
/// — Requires: `offset >= 0`.
/// — Ensures: `decode_cursor(encode_cursor(n)) == Some(n)` para `n >= 0`.
fn encode_cursor(offset: i64) -> String {
    debug_assert!(offset >= 0, "encode_cursor con offset negativo");
    format!("off-{}", offset)
}

fn decode_cursor(cursor: &str) -> Option<i64> {
    let out = cursor
        .strip_prefix("off-")?
        .parse::<i64>()
        .ok()
        .filter(|n| *n >= 0);
    debug_assert!(out.map(|n| n >= 0).unwrap_or(true));
    out
}

// --- Formato de respuesta (#40) ---

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResponseFormat {
    Concise,
    Detailed,
}

/// Lee `response_format`; si no viene, usa el default de la herramienta.
fn response_format(a: &Value, default: ResponseFormat) -> ResponseFormat {
    match a.get("response_format").and_then(Value::as_str) {
        Some("concise") => ResponseFormat::Concise,
        Some("detailed") => ResponseFormat::Detailed,
        _ => default,
    }
}

/// wa_read_chat (app): concise deja solo el texto; detailed añade metadatos al final.
fn app_read_output(text: &str, to: &str, last: i64, fmt: ResponseFormat) -> String {
    let body = text.trim_end();
    match fmt {
        ResponseFormat::Concise => body.to_string(),
        ResponseFormat::Detailed => format!(
            "{}\n--- \n[wa_read_chat] chat={} · últimos={} · canal=app",
            body, to, last
        ),
    }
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
            | "waweb_send_file"
            | "wa_reply"
            | "wa_forward"
            | "wa_delete_message"
            | "wa_search_in_chat"
            | "wa_download_media"
            | "wa_mark_read"
            | "wa_group_info"
            | "wa_export_chat"
            | "waweb_search_messages"
            | "waweb_reply"
            | "waweb_mark_read"
            | "waweb_download_media"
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
    if matches!(
        name,
        "wa_send_text" | "waweb_send_text" | "wa_reply" | "waweb_reply"
    ) && text.trim().is_empty()
    {
        return ToolOut::err("Falta el parámetro \"text\" (string no vacío). Ejemplo: {\"to\": \"3000000000\", \"text\": \"Hola\", \"dryRun\": true}");
    }
    let target = a
        .get("target")
        .and_then(Value::as_str)
        .map(util::normalize_to)
        .unwrap_or_default();
    if name == "wa_forward" {
        if target.is_empty() {
            return ToolOut::err("Falta el parámetro \"target\" (chat destino del reenvío). Ejemplo: {\"to\": \"@origen\", \"target\": \"@destino\"}.");
        }
        if target.starts_with('-') {
            return ToolOut::err("El parámetro \"target\" no puede empezar por \"-\" (se confundiría con una opción de PowerShell).");
        }
    }
    let query = a.get("query").and_then(Value::as_str).unwrap_or("");
    if matches!(name, "wa_search_in_chat" | "waweb_search_messages") && query.trim().is_empty() {
        return ToolOut::err("Falta el parámetro \"query\" (string no vacío). Ejemplo: {\"to\": \"@contacto\", \"query\": \"factura\"}");
    }
    if name == "wa_delete_message" && a.get("confirmDelete").and_then(Value::as_bool) != Some(true)
    {
        return ToolOut::err(
            "Falta el parámetro \"confirmDelete\": true (borrar un mensaje es irreversible).",
        );
    }
    let file_path = a.get("path").and_then(Value::as_str).unwrap_or("");
    if matches!(name, "wa_send_file" | "waweb_send_file") {
        if file_path.trim().is_empty() {
            return ToolOut::err("Falta el parámetro \"path\" (ruta absoluta del archivo).");
        }
        if util::is_forbidden_path(file_path) {
            return ToolOut::err("Las rutas UNC o de dispositivo (\\\\servidor, //servidor, \\\\?\\, \\\\.\\) no están permitidas.");
        }
        let max_bytes = if name == "waweb_send_file" {
            ctx.cfg.waweb_max_file_bytes
        } else {
            100 * 1024 * 1024
        };
        if let Err(e) = util::valid_file_path(file_path, max_bytes) {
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

    let is_send = matches!(
        name,
        "wa_send_text"
            | "wa_send_file"
            | "waweb_send_text"
            | "waweb_send_file"
            | "wa_reply"
            | "waweb_reply"
            | "wa_forward"
    );
    // Quien recibe el mensaje: en un reenvío es el destino, no el chat de origen.
    let recipient = if name == "wa_forward" { &target } else { &to };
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
        if !dry && ctx.cfg.no_send {
            return ToolOut::err("Envío real bloqueado por --no-send / WA_NO_SEND=1. Usa dryRun:true para revisar sin enviar.");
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
                extra: None,
            };
        }
    }
    let real_send = is_send && !dry;
    if real_send {
        if let Err(e) = check_policy(ctx, recipient) {
            return ToolOut::err(e);
        }
        idem_reserve(ctx, idem_key);
        throttle(ctx);
    }

    let mut out = match name {
        "wa_help" => ToolOut::ok(crate::mcp::instructions()),
        "wa_metrics" => match serde_json::to_string_pretty(&ctx.metrics.summary()) {
            Ok(s) => ToolOut::ok(s),
            Err(e) => ToolOut::err(e.to_string()),
        },
        "wa_status" => {
            // UIA nativa primero (ventana/proceso sin arrancar PowerShell); si no
            // hay ventana, PowerShell la abre como siempre.
            let app = if ctx.force_ps {
                run_wa(ctx, &["status"], key)
            } else {
                match run_uia(ctx, &["status"], key) {
                    Ok(t) => Ok(t),
                    Err(_) => run_wa(ctx, &["status"], key),
                }
            };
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
        "wa_open_app" => native_or_ps(ctx, &["openapp"], &["openapp"], key),
        "wa_list_chats" => {
            let limit = util::clamp_int(a.get("limit").and_then(Value::as_i64), 1, 100, 40);
            let offset = match a.get("cursor").and_then(Value::as_str) {
                Some(c) if !c.is_empty() => match decode_cursor(c) {
                    Some(o) => o,
                    None => {
                        return ToolOut::err(format!(
                            "Cursor inválido: \"{}\". Usa el nextCursor de una respuesta anterior.",
                            c
                        ))
                    }
                },
                _ => a.get("offset").and_then(Value::as_i64).unwrap_or(0).max(0),
            };
            let (ls, os) = (limit.to_string(), offset.to_string());
            let ps_args = ["chats", "-Limit", ls.as_str(), "-Offset", os.as_str()];
            let listed = if ctx.force_ps {
                run_wa(ctx, &ps_args, key)
            } else {
                match run_uia(ctx, &["chats", ls.as_str(), os.as_str()], key) {
                    Ok(t) => Ok(t),
                    Err(_) => run_wa(ctx, &ps_args, key),
                }
            };
            match listed {
                Ok(text) => {
                    let shown = text.lines().filter(|l| !l.trim().is_empty()).count() as i64;
                    let mut out = ToolOut::ok(text);
                    if shown >= limit {
                        out.extra = Some(json!({ "nextCursor": encode_cursor(offset + limit) }));
                    }
                    out
                }
                Err(e) => ToolOut::err(e),
            }
        }
        "wa_search_chats" => native_or_ps(
            ctx,
            &["search", to.as_str()],
            &["search", "-To", to.as_str()],
            key,
        ),
        "wa_open_chat" => {
            if ctx.force_ps {
                ToolOut::from_result(run_wa(ctx, &["open", "-To", to.as_str()], key))
            } else {
                // UIA nativa primero; PowerShell como respaldo.
                match run_uia(ctx, &["open", to.as_str()], key) {
                    Ok(t) => ToolOut::ok(t),
                    Err(e) => match run_wa(ctx, &["open", "-To", to.as_str()], key) {
                        Ok(t) => ToolOut::ok(format!(
                            "{t}\n(Aviso: UIA nativa falló ({e}); se usó PowerShell.)"
                        )),
                        Err(e2) => ToolOut::err(format!("UIA: {e}\nPowerShell: {e2}")),
                    },
                }
            }
        }
        "wa_read_chat" => {
            let last = util::clamp_int(a.get("last").and_then(Value::as_i64), 1, 50, 12);
            let n = last.to_string();
            let scroll = util::clamp_int(a.get("scroll").and_then(Value::as_i64), 0, 50, 0);
            let sc = scroll.to_string();
            let fmt = response_format(a, ResponseFormat::Concise);
            let mut argv = vec!["read", "-To", to.as_str(), "-Last", n.as_str()];
            if scroll > 0 {
                argv.push("-Scroll");
                argv.push(sc.as_str());
            }
            // UIA nativa primero (incluido scroll); PowerShell de respaldo.
            let native = if ctx.force_ps {
                None
            } else {
                run_uia(ctx, &["read", to.as_str(), n.as_str(), sc.as_str()], key).ok()
            };
            match native {
                Some(text) => ToolOut::ok(app_read_output(&text, &to, last, fmt)),
                None => match run_wa(ctx, &argv, key) {
                    Ok(text) => ToolOut::ok(app_read_output(&text, &to, last, fmt)),
                    Err(e) => ToolOut::err(e),
                },
            }
        }
        "wa_reply" => {
            let mut argv = vec!["reply", "-To", to.as_str(), "-Text", text];
            if dry {
                argv.push("-DryRun");
            }
            let mode = if dry { "dry" } else { "real" };
            native_or_ps(ctx, &["reply", to.as_str(), text, mode], &argv, key)
        }
        "wa_forward" => {
            // Sin respaldo de PowerShell: solo la UIA nativa comprueba el destinatario.
            if ctx.force_ps {
                ToolOut::err("wa_forward requiere UIA nativa (quita WA_FORCE_PS).")
            } else {
                let mode = if dry { "dry" } else { "real" };
                ToolOut::from_result(run_uia(
                    ctx,
                    &["forward", to.as_str(), target.as_str(), mode],
                    key,
                ))
            }
        }
        "wa_delete_message" => {
            if dry {
                // Un dryRun jamás debe caer a un borrado real por PowerShell.
                if ctx.force_ps {
                    ToolOut::err(
                        "dryRun de wa_delete_message requiere UIA nativa (quita WA_FORCE_PS).",
                    )
                } else {
                    ToolOut::from_result(run_uia(ctx, &["delete", to.as_str(), "dry"], key))
                }
            } else {
                native_or_ps(
                    ctx,
                    &["delete", to.as_str(), "real"],
                    &["delete", "-To", to.as_str(), "-ConfirmDelete"],
                    key,
                )
            }
        }
        "wa_search_in_chat" => {
            let limit = util::clamp_int(a.get("limit").and_then(Value::as_i64), 1, 40, 20);
            let ls = limit.to_string();
            native_or_ps(
                ctx,
                &["searchchat", to.as_str(), query, ls.as_str()],
                &[
                    "searchchat",
                    "-To",
                    to.as_str(),
                    "-Text",
                    query,
                    "-Limit",
                    ls.as_str(),
                ],
                key,
            )
        }
        "wa_download_media" => native_or_ps(
            ctx,
            &["downloadmedia", to.as_str()],
            &["downloadmedia", "-To", to.as_str()],
            key,
        ),
        "wa_mark_read" => native_or_ps(
            ctx,
            &["markread", to.as_str()],
            &["markread", "-To", to.as_str()],
            key,
        ),
        "wa_group_info" => native_or_ps(
            ctx,
            &["groupinfo", to.as_str()],
            &["groupinfo", "-To", to.as_str()],
            key,
        ),
        "wa_send_text" => app_send(ctx, &to, text, dry, key),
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
            let mut clients: Vec<Client> = match serde_json::from_value(clients_val) {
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
            let st = campaign::load_state(&ctx.data_dir.join("campaign-state.json"));
            let optout = match assistant::load_optout(&ctx.data_dir.join("wa-optout.json")) {
                Ok(list) => list,
                Err(e) => return ToolOut::err(e),
            };
            for c in &mut clients {
                let listed = [&c.contact, &c.name]
                    .into_iter()
                    .flatten()
                    .any(|v| optout.iter().any(|x| assistant::same_contact(x, v)));
                c.opted_out |= listed;
            }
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
        "wa_copy_generate" => {
            let o = HumanizeOptions {
                objetivo: a
                    .get("objetivo")
                    .and_then(Value::as_str)
                    .unwrap_or("general")
                    .to_string(),
                nombre: a
                    .get("nombre")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                tema: a
                    .get("tema")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                tono: a
                    .get("tono")
                    .and_then(Value::as_str)
                    .unwrap_or("cercano")
                    .to_string(),
                idioma: a
                    .get("idioma")
                    .and_then(Value::as_str)
                    .unwrap_or("es")
                    .to_string(),
                max_chars: util::clamp_int(a.get("maxChars").and_then(Value::as_i64), 60, 1000, 320)
                    as usize,
                n: util::clamp_int(a.get("n").and_then(Value::as_i64), 1, 10, 3) as usize,
                seed: None,
            };
            let generated = assistant::copy_generate(&o);
            if generated["count"].as_u64().unwrap_or(0) == 0 {
                ToolOut::err("No se pudo generar copy limpio con esos datos. Cambia el tema o el tono y reintenta.")
            } else {
                ToolOut::ok(serde_json::to_string_pretty(&generated).unwrap_or_default())
            }
        }
        "wa_export_chat" => {
            let last = util::clamp_int(a.get("last").and_then(Value::as_i64), 1, 50, 12);
            let format_raw = a.get("format").and_then(Value::as_str).unwrap_or("md");
            let Some(fmt) = assistant::ExportFormat::parse(format_raw) else {
                return ToolOut::err(format!(
                    "Formato inválido: \"{format_raw}\". Usa txt, md o json."
                ));
            };
            let scroll = util::clamp_int(a.get("scroll").and_then(Value::as_i64), 0, 50, 0);
            let n = last.to_string();
            let sc = scroll.to_string();
            let mut argv = vec!["read", "-To", to.as_str(), "-Last", n.as_str()];
            if scroll > 0 {
                argv.push("-Scroll");
                argv.push(sc.as_str());
            }
            match run_wa(ctx, &argv, key) {
                Ok(content) => {
                    let now = DateTime::now();
                    let body = assistant::export_body(&to, last, fmt, &content, &now.to_iso_utc());
                    let dir = ctx.data_dir.join("exports");
                    let file = dir.join(assistant::export_file_name(
                        &to,
                        now.local_parts(),
                        fmt.ext(),
                    ));
                    if let Err(e) = std::fs::create_dir_all(&dir) {
                        return ToolOut::err(format!("No se pudo crear {}: {e}", dir.display()));
                    }
                    match std::fs::write(&file, body) {
                        Ok(_) => ToolOut::ok(format!(
                            "Chat exportado ({} mensajes, {}): {}",
                            last,
                            fmt.ext(),
                            file.display()
                        )),
                        Err(e) => {
                            ToolOut::err(format!("No se pudo escribir {}: {e}", file.display()))
                        }
                    }
                }
                Err(e) => ToolOut::err(e),
            }
        }
        "wa_contact_lookup" => match run_wa(ctx, &["search", "-To", query], key) {
            Ok(found) => {
                let opted = assistant::is_opted_out(&ctx.data_dir.join("wa-optout.json"), query);
                let body = if found.trim().is_empty() {
                    "(sin coincidencias)".to_string()
                } else {
                    found.trim_end().to_string()
                };
                ToolOut::ok(format!(
                    "{body}\n--- \nopt-out: {}",
                    match opted {
                        Ok(true) => "sí (no contactar)".to_string(),
                        Ok(false) => "no".to_string(),
                        Err(e) => format!("desconocido, no contactar ({e})"),
                    }
                ))
            }
            Err(e) => ToolOut::err(e),
        },
        "wa_optout_add" => {
            let contact = a.get("contact").and_then(Value::as_str).unwrap_or("");
            match assistant::optout_add(&ctx.data_dir.join("wa-optout.json"), contact) {
                Ok(v) => ToolOut::ok(serde_json::to_string_pretty(&v).unwrap_or_default()),
                Err(e) => ToolOut::err(e),
            }
        }
        "wa_optout_list" => {
            let list = match assistant::load_optout(&ctx.data_dir.join("wa-optout.json")) {
                Ok(list) => list,
                Err(e) => return ToolOut::err(e),
            };
            let v = json!({ "total": list.len(), "contacts": list });
            ToolOut::ok(serde_json::to_string_pretty(&v).unwrap_or_default())
        }
        "wa_templates_save" => {
            let name = a.get("name").and_then(Value::as_str).unwrap_or("");
            let tpl_text = a.get("text").and_then(Value::as_str).unwrap_or("");
            match assistant::templates_save(&ctx.data_dir.join("wa-templates.json"), name, tpl_text)
            {
                Ok(v) => ToolOut::ok(serde_json::to_string_pretty(&v).unwrap_or_default()),
                Err(e) => ToolOut::err(e),
            }
        }
        "wa_templates_list" => {
            match assistant::templates_list(&ctx.data_dir.join("wa-templates.json")) {
                Ok(list) => {
                    let v = json!({ "total": list.len(), "templates": list });
                    ToolOut::ok(serde_json::to_string_pretty(&v).unwrap_or_default())
                }
                Err(e) => ToolOut::err(e),
            }
        }
        "wa_config_get" => match assistant::config_get(&crate::config::config_path()) {
            Ok(v) => ToolOut::ok(serde_json::to_string_pretty(&v).unwrap_or_default()),
            Err(e) => ToolOut::err(e),
        },
        "wa_config_set" => {
            let cfg_key = a.get("key").and_then(Value::as_str).unwrap_or("");
            let cfg_value = a.get("value").cloned().unwrap_or(Value::Null);
            match assistant::config_set(&crate::config::config_path(), cfg_key, cfg_value) {
                Ok(v) => ToolOut::ok(format!(
                    "{}\nNota: los cambios aplican al reiniciar el servidor MCP.",
                    serde_json::to_string_pretty(&v).unwrap_or_default()
                )),
                Err(e) => ToolOut::err(e),
            }
        }
        "wa_audit_tail" => {
            let n = util::clamp_int(a.get("lines").and_then(Value::as_i64), 1, 500, 20) as usize;
            let file = ctx.data_dir.join("whatsapp-mcp-audit.jsonl");
            // Descifra con DPAPI las líneas cifradas (audit.encrypt) y deja las viejas en claro.
            let all = crate::audit_crypto::read_lines(&file);
            if all.is_empty() {
                ToolOut::ok(if file.exists() {
                    "(auditoría vacía)"
                } else {
                    "(sin auditoría todavía)"
                })
            } else {
                let start = all.len().saturating_sub(n);
                ToolOut::ok(all[start..].join("\n"))
            }
        }
        "wa_idem_clear" => {
            let mut removed = 0usize;
            if let Ok(mut st) = ctx.state.lock() {
                removed = st.idem.len();
                st.idem.clear();
                state::save_to(&ctx.data_dir, &st);
            }
            ToolOut::ok(format!("{removed} clave(s) de idempotencia borradas."))
        }
        "wa_health" => {
            let app = run_wa(ctx, &["status"], key);
            let browse = run_browse(ctx, &["status", "--json"], key);
            let (ok, report) = assistant::health_report(assistant::HealthChecks {
                version: crate::mcp::VERSION,
                app,
                browse,
                config_path: &crate::config::config_path(),
                data_dir: &ctx.data_dir,
            });
            let text_out = serde_json::to_string_pretty(&report).unwrap_or_default();
            if ok {
                ToolOut::ok(text_out)
            } else {
                ToolOut {
                    is_error: true,
                    text: text_out,
                    code: Some("WA_HEALTH_DEGRADED".to_string()),
                    extra: None,
                }
            }
        }
        "wa_unread_summary" => {
            match run_wa(ctx, &["chats", "-Limit", "100", "-Offset", "0"], key) {
                Ok(chats_text) => ToolOut::ok(assistant::unread_summary_text(
                    &assistant::parse_unread_chats(&chats_text),
                )),
                Err(e) => ToolOut::err(e),
            }
        }
        "wa_campaign_apply" => {
            let plan_file = a.get("planFile").and_then(Value::as_str).unwrap_or("");
            if plan_file.trim().is_empty() {
                return ToolOut::err(
                    "Falta el parámetro \"planFile\" (ruta absoluta del JSON del plan).",
                );
            }
            if util::is_forbidden_path(plan_file) {
                return ToolOut::err(
                    "Las rutas UNC o de dispositivo (\\\\servidor, //servidor, \\\\?\\, \\\\.\\) no están permitidas.",
                );
            }
            if let Err(e) = util::valid_file_path(plan_file, 10 * 1024 * 1024) {
                return ToolOut::err(e);
            }
            let plan_txt = match std::fs::read_to_string(plan_file) {
                Ok(t) => t,
                Err(e) => return ToolOut::err(format!("No se pudo leer {plan_file}: {e}")),
            };
            let plan: Value = match serde_json::from_str(&plan_txt) {
                Ok(v) => v,
                Err(e) => {
                    return ToolOut::err(format!("Plan de campaña inválido: JSON ilegible: {e}"))
                }
            };
            match assistant::campaign_apply(&ctx.data_dir.join("campaign-state.json"), &plan) {
                Ok(v) => ToolOut::ok(serde_json::to_string_pretty(&v).unwrap_or_default()),
                Err(e) => ToolOut::err(e),
            }
        }
        "wa_campaign_send" => {
            let items =
                match campaign::parse_send_queue(&a.get("queue").cloned().unwrap_or(Value::Null)) {
                    Ok(v) => v,
                    Err(e) => return ToolOut::err(e),
                };
            if items.is_empty() {
                return ToolOut::err(
                    "La cola de campaña está vacía: planifica primero con wa_campaign_plan.",
                );
            }
            if !dry && !confirm {
                return ToolOut::err(
                    "Envío bloqueado: pasa dryRun:true para revisar la cola sin enviar, o confirm:true para enviarla.",
                );
            }
            if !dry && ctx.cfg.no_send {
                return ToolOut::err(
                    "Envío real bloqueado por --no-send / WA_NO_SEND=1. Usa dryRun:true.",
                );
            }
            let batch =
                campaign::batch_limit(a.get("maxBatch").and_then(Value::as_i64), items.len());
            let max_wait_ms = util::clamp_int(
                a.get("maxWaitSeconds").and_then(Value::as_i64),
                0,
                3600,
                300,
            ) * 1000;
            let cooldown_days = a
                .get("cooldownDays")
                .and_then(Value::as_f64)
                .map(|v| v.max(0.0))
                .unwrap_or(30.0);
            let max_per_day =
                util::clamp_int(a.get("maxPerDay").and_then(Value::as_i64), 1, 10_000, 20);
            let state_file = ctx.data_dir.join("campaign-state.json");
            let mut cstate = campaign::load_state(&state_file);
            let _guard = ctx.send_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut lines: Vec<String> = Vec::new();
            let mut sent = 0usize;
            let mut skipped = 0usize;
            let mut failure: Option<String> = None;
            for (i, item) in items.iter().take(batch).enumerate() {
                let label = format!("{}/{} {}", i + 1, batch, item.contact);
                if !dry {
                    if campaign::state_is_opt_out(&cstate, &item.contact) {
                        lines.push(format!("- {label}: omitido (opt-out)"));
                        skipped += 1;
                        continue;
                    }
                    if campaign::contact_in_cooldown(
                        &cstate,
                        &item.contact,
                        DateTime::now(),
                        cooldown_days,
                    ) {
                        lines.push(format!("- {label}: omitido (cooldown de campaña)"));
                        skipped += 1;
                        continue;
                    }
                    if campaign::remaining_today(&cstate, DateTime::now(), max_per_day) <= 0 {
                        lines.push(format!(
                            "- {label}: no enviado (límite diario de campaña alcanzado)"
                        ));
                        break;
                    }
                }
                let wait = campaign::wait_ms(&item.scheduled_at, DateTime::now());
                if wait > max_wait_ms {
                    lines.push(format!(
                        "- {label}: no enviado; programado para {} (espera {}s > máximo {}s)",
                        item.scheduled_at,
                        wait / 1000,
                        max_wait_ms / 1000
                    ));
                    break;
                }
                if wait > 0 {
                    std::thread::sleep(Duration::from_millis(wait as u64));
                }
                if !dry {
                    if let Err(e) = check_policy(ctx, &item.contact) {
                        lines.push(format!("- {label}: no enviado ({e})"));
                        break;
                    }
                    throttle(ctx);
                }
                let out = app_send(ctx, &item.contact, &item.text, dry, key);
                if out.is_error {
                    lines.push(format!("- {label}: falló: {}", out.text));
                    if !dry && out.text.contains(uia_app::MAYBE_SENT_PREFIX) {
                        // El mensaje pudo salir: se registra para no reenviarlo.
                        register_send(ctx, &item.contact);
                        campaign::record_send(&mut cstate, &item.contact, DateTime::now());
                        let _ = campaign::save_state(&state_file, &cstate);
                    }
                    failure = Some(out.text);
                    break;
                }
                lines.push(format!(
                    "- {label}: enviado{}",
                    if dry { " (dryRun; no se registra)" } else { "" }
                ));
                sent += 1;
                if !dry {
                    register_send(ctx, &item.contact);
                    campaign::record_send(&mut cstate, &item.contact, DateTime::now());
                    if let Err(e) = campaign::save_state(&state_file, &cstate) {
                        lines.push(format!(
                            "- aviso: no se pudo guardar campaign-state.json: {e}"
                        ));
                    }
                }
            }
            match failure {
                Some(e) => ToolOut::err(format!(
                    "Campaña detenida con progreso parcial ({sent} enviado(s), {skipped} omitido(s)): {e}\n{}",
                    lines.join("\n")
                )),
                None => ToolOut::ok(format!(
                    "Campaña procesada (lote {batch}/{}): {sent} enviado(s), {skipped} omitido(s){}:\n{}",
                    items.len(),
                    if dry { " [dryRun]" } else { "" },
                    lines.join("\n")
                )),
            }
        }
        "waweb_open" => match exclusive(ctx, &ctx.web_lock, "wa-web.lock", key, || {
            ensure_tab(ctx, key)
        }) {
            Ok(_) => ToolOut::ok("Pestaña de WhatsApp Web lista."),
            Err(e) => ToolOut::err(e),
        },
        "waweb_list_chats" => ToolOut::from_result(run_web(ctx, script_list_chats(), key)),
        "waweb_read_chat" => {
            let n = util::clamp_int(a.get("last").and_then(Value::as_i64), 1, 50, 12);
            let fmt = response_format(a, ResponseFormat::Detailed);
            ToolOut::from_result(run_web(
                ctx,
                &script_read_chat(&to, n, fmt == ResponseFormat::Concise),
                key,
            ))
        }
        "waweb_send_text" => {
            ToolOut::from_result(run_web(ctx, &script_send_text(&to, text, dry), key))
        }
        "waweb_status" => {
            let st = run_browse(ctx, &["status", "--json"], key);
            let tabs_res = run_browse(ctx, &["tabs"], key);
            let tabs = tabs_res
                .as_ref()
                .map(|t| web::parse_browse_tabs(t))
                .unwrap_or_default();
            let wa = web::pick_wa_tab(&tabs, "web.whatsapp.com");
            let browser = match &st {
                Ok(txt) => serde_json::from_str::<Value>(txt).unwrap_or_else(|_| json!(txt.trim())),
                Err(e) => json!(e),
            };
            let report = json!({
                "navegador": browser,
                "pestana": wa.map(|t| json!({ "id": t.id, "url": t.url, "titulo": t.title, "ocupada": t.busy })),
                "pestanasListadas": tabs.len()
            });
            ToolOut::ok(serde_json::to_string_pretty(&report).unwrap_or_default())
        }
        "waweb_search_messages" => {
            let limit = util::clamp_int(a.get("limit").and_then(Value::as_i64), 1, 100, 20);
            let fmt = response_format(a, ResponseFormat::Detailed);
            match run_web(ctx, &web::script_search_messages(&to, query, limit), key) {
                Ok(text_out) => {
                    if fmt == ResponseFormat::Concise {
                        match serde_json::from_str::<Value>(&text_out) {
                            Ok(v) => ToolOut::ok(web::format_search_text(&v)),
                            Err(_) => ToolOut::ok(text_out),
                        }
                    } else {
                        ToolOut::ok(text_out)
                    }
                }
                Err(e) => ToolOut::err(e),
            }
        }
        "waweb_send_file" => {
            let caption = a.get("caption").and_then(Value::as_str).unwrap_or("");
            let bytes = match std::fs::read(file_path) {
                Ok(b) => b,
                Err(e) => return ToolOut::err(format!("No se pudo leer el archivo: {e}")),
            };
            let name = std::path::Path::new(file_path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("adjunto");
            let script = web::script_send_file(
                &to,
                name,
                web::mime_type_for(name),
                &web::base64_encode(&bytes),
                caption,
                dry,
            );
            ToolOut::from_result(run_web(ctx, &script, key))
        }
        "waweb_reply" => {
            let quote = a.get("quote").and_then(Value::as_str).unwrap_or("");
            ToolOut::from_result(run_web(ctx, &web::script_reply(&to, text, quote, dry), key))
        }
        "waweb_mark_read" => ToolOut::from_result(run_web(ctx, &web::script_mark_read(&to), key)),
        "waweb_download_media" => {
            let match_text = a.get("match").and_then(Value::as_str).unwrap_or("");
            let last = util::clamp_int(a.get("last").and_then(Value::as_i64), 1, 100, 20);
            ToolOut::from_result(run_web(
                ctx,
                &web::script_download_media(&to, match_text, last),
                key,
            ))
        }
        "waweb_export_contacts" => {
            let limit = util::clamp_int(a.get("limit").and_then(Value::as_i64), 1, 5000, 500);
            match run_web(ctx, web::script_export_contacts(), key) {
                Ok(text_out) => {
                    let rows: Vec<Value> = serde_json::from_str::<Value>(&text_out)
                        .ok()
                        .and_then(|v| v.as_array().cloned())
                        .unwrap_or_default()
                        .into_iter()
                        .take(limit as usize)
                        .collect();
                    let dir = if a.get("outputDir").and_then(Value::as_str) == Some("media") {
                        crate::config::root_dir().join("media")
                    } else {
                        ctx.data_dir.clone()
                    };
                    let file = dir.join(format!(
                        "contacts-{}.csv",
                        assistant::compact_timestamp(DateTime::now().local_parts())
                    ));
                    if let Err(e) = std::fs::create_dir_all(&dir) {
                        return ToolOut::err(format!("No se pudo crear {}: {e}", dir.display()));
                    }
                    let csv = format!(
                        "\u{feff}{}",
                        assistant::to_csv(&rows, &["id", "name", "phone"])
                    );
                    match std::fs::write(&file, csv) {
                        Ok(_) => ToolOut::ok(format!(
                            "Contactos exportados: {} → {}",
                            rows.len(),
                            file.display()
                        )),
                        Err(e) => {
                            ToolOut::err(format!("No se pudo escribir {}: {e}", file.display()))
                        }
                    }
                }
                Err(e) => ToolOut::err(e),
            }
        }
        other => ToolOut::err(format!("Herramienta no implementada en Rust: {other}")),
    };

    // Verificación post-envío (solo app): nunca afecta a la contabilidad del envío.
    if !out.is_error && matches!(name, "wa_send_text" | "wa_reply") && !dry {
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

    if (real_send && !out.is_error) || (real_send && out.text.contains(uia_app::MAYBE_SENT_PREFIX))
    {
        register_send(ctx, recipient);
    }
    if is_send && !dry {
        idem_store(ctx, idem_key, &out);
    }
    let audit_action = is_send
        || matches!(
            name,
            "wa_delete_message"
                | "wa_download_media"
                | "wa_mark_read"
                | "wa_export_chat"
                | "wa_optout_add"
                | "wa_templates_save"
                | "wa_config_set"
                | "wa_idem_clear"
                | "wa_campaign_apply"
                | "wa_campaign_send"
                | "waweb_export_contacts"
                | "waweb_mark_read"
                | "waweb_download_media"
        );
    if audit_action {
        audit(
            ctx,
            json!({
                "tool": name,
                "to": to,
                "target": a.get("target"),
                "query": a.get("query"),
                "key": a.get("key"),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_dir(tag: &str) -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!(
            "wa-dispatch-{}-{}-{}",
            tag,
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn calls_log() -> Arc<Mutex<Vec<Vec<String>>>> {
        Arc::new(Mutex::new(Vec::new()))
    }

    fn recording_runner(calls: Arc<Mutex<Vec<Vec<String>>>>) -> Runner {
        Arc::new(move |args, _key| {
            calls
                .lock()
                .unwrap()
                .push(args.iter().map(|s| s.to_string()).collect());
            Ok("ok".to_string())
        })
    }

    fn test_ctx(dir: &std::path::Path, wa: Runner, br: Runner) -> Ctx {
        test_ctx_full(
            dir,
            wa,
            br,
            Arc::new(|_args, _input, _key| Ok("ok".to_string())),
        )
    }

    fn test_ctx_full(dir: &std::path::Path, wa: Runner, br: Runner, stdin: RunnerStdin) -> Ctx {
        let cfg = Config {
            min_send_interval_ms: 0,
            ..Config::default()
        };
        Ctx {
            cfg,
            state: Arc::new(Mutex::new(State::default())),
            state_error: None,
            reg: runners::new_registry(),
            send_lock: Mutex::new(()),
            app_lock: Mutex::new(()),
            web_lock: Mutex::new(()),
            cancelled: Arc::new(Mutex::new(std::collections::HashSet::new())),
            sem: Semaphore::new(4),
            data_dir: dir.to_path_buf(),
            runner_wa: wa,
            runner_browse: br,
            runner_browse_stdin: stdin,
            runner_uia: Arc::new(|_args, _key| Err("UIA no disponible (prueba)".to_string())),
            force_ps: false,
            metrics: Arc::new(MetricsLog::load(dir.join("wa-metrics.json"))),
        }
    }

    fn test_ctx_uia(dir: &std::path::Path, wa: Runner, br: Runner, uia: Runner) -> Ctx {
        let mut ctx = test_ctx(dir, wa, br);
        ctx.runner_uia = uia;
        ctx
    }

    /// Runner UIA falso que registra las operaciones y puede fallar.
    fn recording_uia(calls: Arc<Mutex<Vec<Vec<String>>>>, fail: bool) -> Runner {
        Arc::new(move |args, _key| {
            calls
                .lock()
                .unwrap()
                .push(args.iter().map(|s| s.to_string()).collect());
            if fail {
                Err("UIA no disponible (prueba)".to_string())
            } else {
                Ok("uia ok".to_string())
            }
        })
    }

    fn sent_calls(calls: &Arc<Mutex<Vec<Vec<String>>>>) -> usize {
        calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.first().map(|s| s == "send").unwrap_or(false))
            .count()
    }

    #[test]
    fn gate_dryrun_confirm() {
        let dir = temp_dir("gate");
        let calls = calls_log();
        let ctx = test_ctx(
            &dir,
            recording_runner(calls.clone()),
            recording_runner(calls_log()),
        );
        let base = json!({ "to": "3001112233", "text": "hola" });

        let blocked = dispatch(&ctx, "wa_send_text", &base, "k1");
        assert!(blocked.is_error);
        assert!(blocked.text.contains("dryRun"));
        assert!(calls.lock().unwrap().is_empty(), "no debe ejecutar nada");

        let mut dry = base.clone();
        dry["dryRun"] = json!(true);
        let dry_out = dispatch(&ctx, "wa_send_text", &dry, "k2");
        assert!(!dry_out.is_error, "{}", dry_out.text);
        assert_eq!(calls.lock().unwrap()[0][0], "send");
        assert!(calls.lock().unwrap()[0].contains(&"-DryRun".to_string()));
        assert!(
            ctx.state.lock().unwrap().contacts.is_empty(),
            "dryRun no registra envío"
        );

        let mut confirmed = base.clone();
        confirmed["confirm"] = json!(true);
        let out = dispatch(&ctx, "wa_send_text", &confirmed, "k3");
        assert!(!out.is_error, "{}", out.text);
        let st = ctx.state.lock().unwrap();
        assert_eq!(st.contacts.get("3001112233").unwrap().count, 1);
        drop(st);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn idempotencia_reserva_resultado_y_ttl() {
        let dir = temp_dir("idem");
        let calls = calls_log();
        let mut ctx = test_ctx(
            &dir,
            recording_runner(calls.clone()),
            recording_runner(calls_log()),
        );
        let args = json!({ "to": "3001112233", "text": "hola", "confirm": true, "idempotencyKey": "idem-1" });

        let first = dispatch(&ctx, "wa_send_text", &args, "k1");
        assert!(!first.is_error, "{}", first.text);
        {
            let st = ctx.state.lock().unwrap();
            let e = st.idem.get("idem-1").expect("reserva guardada");
            assert!(!e.pending, "tras ejecutar deja de estar pendiente");
        }
        let second = dispatch(&ctx, "wa_send_text", &args, "k2");
        assert_eq!(second.code.as_deref(), Some("WA_IDEMPOTENT"));
        assert!(second.text.contains("Resultado previo"));
        assert_eq!(sent_calls(&calls), 1, "solo se ejecuta una vez");

        // Pendiente vigente: se rechaza.
        ctx.state.lock().unwrap().idem.insert(
            "pend".into(),
            IdemEntry {
                ts: state::now_ms(),
                is_error: false,
                text: String::new(),
                pending: true,
            },
        );
        let pending = dispatch(
            &ctx,
            "wa_send_text",
            &json!({ "to": "3001112233", "text": "hola", "confirm": true, "idempotencyKey": "pend" }),
            "k3",
        );
        assert!(pending.is_error);
        assert!(pending.text.contains("en curso"));
        assert_eq!(sent_calls(&calls), 1);

        // Pendiente expirado (TTL 5 min): se vuelve a ejecutar.
        // (cooldown a 0: el envío anterior de este mismo contacto ya cuenta)
        ctx.cfg.cooldown_hours_per_contact = 0.0;
        ctx.state.lock().unwrap().idem.insert(
            "pend".into(),
            IdemEntry {
                ts: state::now_ms() - 6 * 60 * 1000,
                is_error: false,
                text: String::new(),
                pending: true,
            },
        );
        let retried = dispatch(
            &ctx,
            "wa_send_text",
            &json!({ "to": "3001112233", "text": "hola", "confirm": true, "idempotencyKey": "pend" }),
            "k4",
        );
        assert!(!retried.is_error, "{}", retried.text);
        assert_eq!(sent_calls(&calls), 2);

        // Error reciente (TTL 10 min): se devuelve el fallo previo.
        ctx.state.lock().unwrap().idem.insert(
            "err".into(),
            IdemEntry {
                ts: state::now_ms(),
                is_error: true,
                text: "[WA_TIMEOUT] falló".into(),
                pending: false,
            },
        );
        let err = dispatch(
            &ctx,
            "wa_send_text",
            &json!({ "to": "3001112233", "text": "hola", "confirm": true, "idempotencyKey": "err" }),
            "k5",
        );
        assert!(err.is_error);
        assert!(err.text.contains("WA_TIMEOUT"));
        assert_eq!(sent_calls(&calls), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn allowlist_cooldown_y_limite_diario() {
        let dir = temp_dir("policy");
        let calls = calls_log();
        let mut ctx = test_ctx(
            &dir,
            recording_runner(calls.clone()),
            recording_runner(calls_log()),
        );

        ctx.cfg.allowlist = vec!["3001112233".into()];
        let denied = dispatch(
            &ctx,
            "wa_send_text",
            &json!({ "to": "3009999999", "text": "hola", "confirm": true }),
            "k1",
        );
        assert!(denied.is_error);
        assert!(denied.text.contains("lista blanca"));
        assert_eq!(sent_calls(&calls), 0);

        ctx.cfg.allowlist.clear();
        ctx.state.lock().unwrap().contacts.insert(
            "3001112233".into(),
            crate::state::ContactRec {
                last_at: state::now_ms(),
                day: String::new(),
                count: 0,
            },
        );
        let cooldown = dispatch(
            &ctx,
            "wa_send_text",
            &json!({ "to": "3001112233", "text": "hola", "confirm": true }),
            "k2",
        );
        assert!(cooldown.is_error);
        assert!(cooldown.text.contains("Cooldown"));
        assert_eq!(sent_calls(&calls), 0);

        ctx.cfg.cooldown_hours_per_contact = 0.0;
        ctx.cfg.daily_limit_per_contact = 30;
        let today = DateTime::now().local_day_key();
        ctx.state.lock().unwrap().contacts.insert(
            "3001112233".into(),
            crate::state::ContactRec {
                last_at: 0,
                day: today,
                count: 30,
            },
        );
        let limit = dispatch(
            &ctx,
            "wa_send_text",
            &json!({ "to": "3001112233", "text": "hola", "confirm": true }),
            "k3",
        );
        assert!(limit.is_error);
        assert!(limit.text.contains("Límite diario"));
        assert_eq!(sent_calls(&calls), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn no_send_bloquea_envios_reales_pero_no_dryrun() {
        let dir = temp_dir("nosend");
        let calls = calls_log();
        let mut ctx = test_ctx(
            &dir,
            recording_runner(calls.clone()),
            recording_runner(calls_log()),
        );
        ctx.cfg.no_send = true;

        let blocked = dispatch(
            &ctx,
            "wa_send_text",
            &json!({ "to": "3001112233", "text": "hola", "confirm": true }),
            "k1",
        );
        assert!(blocked.is_error);
        assert!(blocked.text.contains("no-send"));
        assert_eq!(sent_calls(&calls), 0);

        let dry = dispatch(
            &ctx,
            "wa_send_text",
            &json!({ "to": "3001112233", "text": "hola", "dryRun": true }),
            "k2",
        );
        assert!(!dry.is_error, "{}", dry.text);
        assert_eq!(sent_calls(&calls), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn dos_envios_simultaneos_con_la_misma_clave_ejecutan_uno_solo() {
        let dir = temp_dir("concurrent");
        let exec = Arc::new(AtomicUsize::new(0));
        let runner: Runner = {
            let exec = exec.clone();
            Arc::new(move |args, _key| {
                if args.first() == Some(&"send") {
                    exec.fetch_add(1, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(150));
                }
                Ok("ok".to_string())
            })
        };
        let ctx = Arc::new(test_ctx(&dir, runner, recording_runner(calls_log())));
        let args =
            json!({ "to": "3001112233", "text": "hola", "confirm": true, "idempotencyKey": "dup" });
        let spawn = |key: &'static str, args: Value| {
            let ctx = ctx.clone();
            std::thread::spawn(move || dispatch(&ctx, "wa_send_text", &args, key))
        };
        let h1 = spawn("k1", args.clone());
        let h2 = spawn("k2", args.clone());
        let a = h1.join().unwrap();
        let b = h2.join().unwrap();
        assert_eq!(
            exec.load(Ordering::SeqCst),
            1,
            "solo uno debe ejecutar el envío"
        );
        let idem = [a, b]
            .iter()
            .filter(|o| o.code.as_deref() == Some("WA_IDEMPOTENT"))
            .count();
        assert_eq!(idem, 1, "el segundo recibe el resultado idempotente");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn auditoria_rota_y_enmascara_con_privacy_mode() {
        let dir = temp_dir("audit");
        let mut ctx = test_ctx(
            &dir,
            recording_runner(calls_log()),
            recording_runner(calls_log()),
        );
        ctx.cfg.audit.max_bytes = 1024;
        ctx.cfg.audit.keep_files = 2;

        audit(
            &ctx,
            json!({ "tool": "wa_send_text", "to": "+573001234567", "marca": "primera", "text": "x".repeat(3000) }),
        );
        audit(
            &ctx,
            json!({ "tool": "wa_send_text", "to": "+573001234567", "marca": "segunda" }),
        );
        let rotated = dir.join("whatsapp-mcp-audit.jsonl.1");
        assert!(rotated.exists(), "el archivo grande debe rotarse a .1");
        let old = std::fs::read_to_string(&rotated).unwrap();
        assert!(old.contains("primera"));
        let current = std::fs::read_to_string(dir.join("whatsapp-mcp-audit.jsonl")).unwrap();
        assert!(current.contains("segunda"));

        ctx.cfg.privacy_mode = true;
        audit(
            &ctx,
            json!({ "tool": "wa_send_text", "to": "+573001234567", "marca": "privada" }),
        );
        let current = std::fs::read_to_string(dir.join("whatsapp-mcp-audit.jsonl")).unwrap();
        let last_line = current.lines().last().unwrap();
        assert!(
            !last_line.contains("300123"),
            "no debe quedar el número: {last_line}"
        );
        assert!(last_line.contains("4567"), "conserva los últimos 4 dígitos");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn list_chats_pagina_con_cursor_opaco() {
        let dir = temp_dir("cursor");
        let calls = calls_log();
        let runner: Runner = {
            let calls = calls.clone();
            Arc::new(move |args, _key| {
                calls
                    .lock()
                    .unwrap()
                    .push(args.iter().map(|s| s.to_string()).collect());
                Ok("A\nB\nC".to_string())
            })
        };
        let ctx = test_ctx(&dir, runner, recording_runner(calls_log()));

        let page = dispatch(&ctx, "wa_list_chats", &json!({ "limit": 3 }), "k1");
        assert!(!page.is_error);
        assert_eq!(page.extra.unwrap()["nextCursor"], encode_cursor(3));

        let next = dispatch(
            &ctx,
            "wa_list_chats",
            &json!({ "limit": 3, "cursor": "off-3" }),
            "k2",
        );
        assert!(!next.is_error);
        let used = calls.lock().unwrap()[1].clone();
        let pos = used.iter().position(|a| a == "-Offset").unwrap();
        assert_eq!(used[pos + 1], "3");

        let bad = dispatch(&ctx, "wa_list_chats", &json!({ "cursor": "basura" }), "k3");
        assert!(bad.is_error);
        assert!(bad.text.contains("Cursor inválido"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn contratos_cursor_allowlist_y_clave() {
        // El cursor viaja ida y vuelta; lo negativo y la basura no decodifican.
        for n in [0i64, 1, 40, 9999] {
            assert_eq!(decode_cursor(&encode_cursor(n)), Some(n));
        }
        assert_eq!(decode_cursor("off--1"), None);
        assert_eq!(decode_cursor("basura"), None);
        assert_eq!(decode_cursor(""), None);
        // Allowlist: vacía = abierto; `*` = abierto; sufijo `*` = prefijo; resto exacto.
        assert!(allowlist_match(&[], "3001112233"));
        assert!(allowlist_match(&["*".to_string()], "cualquiera"));
        assert!(allowlist_match(&["57*".to_string()], "573001112233"));
        assert!(!allowlist_match(&["57*".to_string()], "13001112233"));
        assert!(allowlist_match(
            &["+57 300 111 2233".to_string()],
            "573001112233"
        ));
        assert!(!allowlist_match(&["3001112233".to_string()], "3001119999"));
        // contact_key: mismo número, distinta escritura → misma clave.
        assert_eq!(contact_key("+57 300 111 2233"), contact_key("573001112233"));
        assert_eq!(contact_key("@Juan"), contact_key("@juan"));
    }

    #[test]
    fn read_chat_response_format_concise_y_detailed() {
        let dir = temp_dir("read");
        let runner: Runner = Arc::new(|_args, _key| Ok("Ana: hola\nBeto: qué más".to_string()));
        let ctx = test_ctx(&dir, runner, recording_runner(calls_log()));

        let concise = dispatch(&ctx, "wa_read_chat", &json!({ "to": "3001112233" }), "k1");
        assert_eq!(concise.text, "Ana: hola\nBeto: qué más");

        let detailed = dispatch(
            &ctx,
            "wa_read_chat",
            &json!({ "to": "3001112233", "response_format": "detailed" }),
            "k2",
        );
        assert!(detailed.text.contains("[wa_read_chat]"));
        assert!(detailed.text.contains("Ana: hola"));

        assert!(script_read_chat("3001112233", 5, true).contains("map(m => m.texto)"));
        assert!(script_read_chat("3001112233", 5, false).contains("JSON.stringify(msgs"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn wa_metrics_responde_el_resumen() {
        let dir = temp_dir("metrics");
        let ctx = test_ctx(
            &dir,
            recording_runner(calls_log()),
            recording_runner(calls_log()),
        );
        let out = dispatch(&ctx, "wa_metrics", &json!({}), "k1");
        assert!(!out.is_error);
        let summary: Value = serde_json::from_str(&out.text).unwrap();
        assert_eq!(summary["totalCalls"], 0);
        assert_eq!(summary["ringBuffer"]["capacity"], crate::metrics::CAPACITY);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reply_pasa_por_el_gate_y_registra_el_envio() {
        let dir = temp_dir("reply-gate");
        let calls = calls_log();
        let ctx = test_ctx(
            &dir,
            recording_runner(calls.clone()),
            recording_runner(calls_log()),
        );
        let base = json!({ "to": "3001112233", "text": "hola" });

        let blocked = dispatch(&ctx, "wa_reply", &base, "k1");
        assert!(blocked.is_error);
        assert!(blocked.text.contains("dryRun"));
        assert!(calls.lock().unwrap().is_empty(), "no debe ejecutar nada");

        let mut dry = base.clone();
        dry["dryRun"] = json!(true);
        let out = dispatch(&ctx, "wa_reply", &dry, "k2");
        assert!(!out.is_error, "{}", out.text);
        let used = calls.lock().unwrap()[0].clone();
        assert_eq!(used[0], "reply");
        assert!(used.contains(&"-DryRun".to_string()));
        assert!(
            ctx.state.lock().unwrap().contacts.is_empty(),
            "dryRun no registra envío"
        );

        let mut confirmed = base.clone();
        confirmed["confirm"] = json!(true);
        let out = dispatch(&ctx, "wa_reply", &confirmed, "k3");
        assert!(!out.is_error, "{}", out.text);
        let log = calls.lock().unwrap().clone();
        assert!(log
            .iter()
            .any(|c| c[0] == "reply" && !c.contains(&"-DryRun".to_string())));
        assert!(
            log.iter().any(|c| c[0] == "read"),
            "verifica leyendo el chat"
        );
        assert_eq!(
            ctx.state
                .lock()
                .unwrap()
                .contacts
                .get("3001112233")
                .unwrap()
                .count,
            1
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn herramientas_de_app_mapean_a_wa_ps1() {
        let dir = temp_dir("app-tools");
        let calls = calls_log();
        let ctx = test_ctx(
            &dir,
            recording_runner(calls.clone()),
            recording_runner(calls_log()),
        );

        let sin_confirmar = dispatch(&ctx, "wa_delete_message", &json!({"to":"3001112233"}), "k2");
        assert!(sin_confirmar.is_error);
        assert!(sin_confirmar.text.contains("confirmDelete"));
        assert!(
            !dispatch(
                &ctx,
                "wa_delete_message",
                &json!({"to":"3001112233","confirmDelete":true}),
                "k3"
            )
            .is_error
        );
        assert!(
            !dispatch(
                &ctx,
                "wa_search_in_chat",
                &json!({"to":"3001112233","query":"factura","limit":5}),
                "k4"
            )
            .is_error
        );
        assert!(!dispatch(&ctx, "wa_download_media", &json!({"to":"3001112233"}), "k5").is_error);
        assert!(!dispatch(&ctx, "wa_mark_read", &json!({"to":"3001112233"}), "k6").is_error);
        assert!(!dispatch(&ctx, "wa_group_info", &json!({"to":"@grupo"}), "k7").is_error);
        assert!(
            !dispatch(
                &ctx,
                "wa_read_chat",
                &json!({"to":"3001112233","scroll":2}),
                "k8"
            )
            .is_error
        );

        let log: Vec<String> = calls.lock().unwrap().iter().map(|c| c.join(" ")).collect();
        let has = |s: &str| log.iter().any(|l| l == s);
        assert!(has("delete -To 3001112233 -ConfirmDelete"), "{log:?}");
        assert!(
            has("searchchat -To 3001112233 -Text factura -Limit 5"),
            "{log:?}"
        );
        assert!(has("downloadmedia -To 3001112233"), "{log:?}");
        assert!(has("markread -To 3001112233"), "{log:?}");
        assert!(has("groupinfo -To @grupo"), "{log:?}");
        assert!(
            log.iter()
                .any(|l| l.starts_with("read -To 3001112233") && l.contains("-Scroll 2")),
            "{log:?}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn export_chat_escribe_en_exports() {
        let dir = temp_dir("export");
        let runner: Runner = Arc::new(|_args, _key| Ok("Ana: hola\nBeto: qué más".to_string()));
        let ctx = test_ctx(&dir, runner, recording_runner(calls_log()));

        let out = dispatch(
            &ctx,
            "wa_export_chat",
            &json!({"to":"3001112233","last":2,"format":"json"}),
            "k1",
        );
        assert!(!out.is_error, "{}", out.text);
        let exports = dir.join("exports");
        let path = std::fs::read_dir(&exports)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert!(path.to_string_lossy().ends_with(".json"), "{path:?}");
        let data: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(data["to"], "3001112233");
        assert_eq!(data["messages"].as_array().unwrap().len(), 2);

        let bad = dispatch(
            &ctx,
            "wa_export_chat",
            &json!({"to":"3001112233","format":"pdf"}),
            "k2",
        );
        assert!(bad.is_error);
        assert!(bad.text.contains("Formato inválido"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn contact_lookup_marca_optout() {
        let dir = temp_dir("lookup");
        assistant::optout_add(&dir.join("wa-optout.json"), "3001112233").unwrap();
        let calls = calls_log();
        let runner: Runner = {
            let calls = calls.clone();
            Arc::new(move |args, _key| {
                calls
                    .lock()
                    .unwrap()
                    .push(args.iter().map(|s| s.to_string()).collect());
                Ok("Ana 4:15 PM hola".to_string())
            })
        };
        let ctx = test_ctx(&dir, runner, recording_runner(calls_log()));
        let out = dispatch(
            &ctx,
            "wa_contact_lookup",
            &json!({"query":"3001112233"}),
            "k1",
        );
        assert!(!out.is_error, "{}", out.text);
        assert!(out.text.contains("opt-out: sí"));
        assert!(out.text.contains("Ana 4:15 PM hola"));
        assert_eq!(calls.lock().unwrap()[0].join(" "), "search -To 3001112233");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn optout_templates_auditoria_e_idem_por_dispatch() {
        let dir = temp_dir("assistant-state");
        let ctx = test_ctx(
            &dir,
            recording_runner(calls_log()),
            recording_runner(calls_log()),
        );

        assert!(
            !dispatch(
                &ctx,
                "wa_optout_add",
                &json!({"contact":"+57 300 111 2233"}),
                "k1"
            )
            .is_error
        );
        let list = dispatch(&ctx, "wa_optout_list", &json!({}), "k2");
        assert!(list.text.contains("3001112233"));
        assert!(list.text.contains("\"total\": 1"));

        assert!(
            !dispatch(
                &ctx,
                "wa_templates_save",
                &json!({"name":"bienvenida","text":"Hola {nombre}"}),
                "k3"
            )
            .is_error
        );
        let tpl = dispatch(&ctx, "wa_templates_list", &json!({}), "k4");
        assert!(tpl.text.contains("bienvenida"));

        std::fs::write(
            dir.join("whatsapp-mcp-audit.jsonl"),
            "{\"a\":1}\n{\"b\":2}\n{\"c\":3}\n",
        )
        .unwrap();
        let tail = dispatch(&ctx, "wa_audit_tail", &json!({"lines":2}), "k5");
        assert!(!tail.text.contains("{\"a\":1}"));
        assert!(tail.text.contains("{\"b\":2}") && tail.text.contains("{\"c\":3}"));

        ctx.state.lock().unwrap().idem.insert(
            "x".into(),
            IdemEntry {
                ts: state::now_ms(),
                is_error: false,
                text: String::new(),
                pending: false,
            },
        );
        let clear = dispatch(&ctx, "wa_idem_clear", &json!({}), "k6");
        assert!(clear.text.contains("1 clave"));
        assert!(ctx.state.lock().unwrap().idem.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unread_summary_usa_chats() {
        let dir = temp_dir("unread");
        let calls = calls_log();
        let runner: Runner = {
            let calls = calls.clone();
            Arc::new(move |args, _key| {
                calls
                    .lock()
                    .unwrap()
                    .push(args.iter().map(|s| s.to_string()).collect());
                Ok("2 unread messages Ana 9:05 AM hola\nBeto 10:00 AM sin leer".to_string())
            })
        };
        let ctx = test_ctx(&dir, runner, recording_runner(calls_log()));
        let out = dispatch(&ctx, "wa_unread_summary", &json!({}), "k1");
        assert!(!out.is_error);
        assert!(out.text.contains("1 chat(s)"));
        assert!(out.text.contains("- (2) Ana 9:05 AM hola"));
        assert_eq!(
            calls.lock().unwrap()[0].join(" "),
            "chats -Limit 100 -Offset 0"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn health_combina_canales_config_y_auditoria() {
        let dir = temp_dir("health-dispatch");
        let ctx = test_ctx(
            &dir,
            recording_runner(calls_log()),
            recording_runner(calls_log()),
        );
        let out = dispatch(&ctx, "wa_health", &json!({}), "k1");
        assert!(!out.is_error, "{}", out.text);
        let report: Value = serde_json::from_str(&out.text).unwrap();
        assert_eq!(report["ok"], true);
        assert_eq!(report["app"]["ok"], true);
        assert_eq!(report["browse"]["ok"], true);
        assert!(report["version"].as_str().unwrap().len() > 3);
        assert_eq!(report["audit"]["ok"], true);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn campaign_apply_marca_el_plan_en_campaign_state() {
        let dir = temp_dir("campaign-apply-dispatch");
        let plan_path = dir.join("plan.json");
        std::fs::write(
            &plan_path,
            r#"{"queue":[{"contact":"3001112233","scheduledAt":"2026-01-15T14:00:00.000Z"}]}"#,
        )
        .unwrap();
        let ctx = test_ctx(
            &dir,
            recording_runner(calls_log()),
            recording_runner(calls_log()),
        );
        let out = dispatch(
            &ctx,
            "wa_campaign_apply",
            &json!({"planFile": plan_path.to_string_lossy()}),
            "k1",
        );
        assert!(!out.is_error, "{}", out.text);
        let st = crate::campaign::load_state(&dir.join("campaign-state.json"));
        assert!(st.contacts.contains_key("3001112233"));

        let missing = dispatch(
            &ctx,
            "wa_campaign_apply",
            &json!({"planFile": dir.join("nope.json").to_string_lossy()}),
            "k2",
        );
        assert!(missing.is_error);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn optout_bloquea_envios_reales() {
        let dir = temp_dir("optout-send");
        assistant::optout_add(&dir.join("wa-optout.json"), "3001112233").unwrap();
        let calls = calls_log();
        let ctx = test_ctx(
            &dir,
            recording_runner(calls.clone()),
            recording_runner(calls_log()),
        );
        let out = dispatch(
            &ctx,
            "wa_send_text",
            &json!({"to":"3001112233","text":"hola","confirm":true}),
            "k1",
        );
        assert!(out.is_error);
        assert!(out.text.contains("opt-out"));
        assert!(calls.lock().unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn campaign_plan_respeta_optout_externo() {
        let dir = temp_dir("campaign-optout");
        assistant::optout_add(&dir.join("wa-optout.json"), "3001112233").unwrap();
        let ctx = test_ctx(
            &dir,
            recording_runner(calls_log()),
            recording_runner(calls_log()),
        );
        let out = dispatch(
            &ctx,
            "wa_campaign_plan",
            &json!({
                "clients": [{"name":"Ana","contact":"3001112233","lastInboundAt":"2025-12-01T10:00:00.000Z"}],
                "quietHours": {"enabled": false}
            }),
            "k1",
        );
        assert!(!out.is_error, "{}", out.text);
        let plan: Value = serde_json::from_str(&out.text).unwrap();
        assert_eq!(plan["queue"].as_array().unwrap().len(), 0);
        assert!(plan["rejected"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("opt-out"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn web_status_parsea_navegador_y_pestana() {
        let dir = temp_dir("web-status");
        let browse: Runner = Arc::new(|args, _key| {
            if args.first() == Some(&"tabs") {
                Ok("whatsapp-web https://web.whatsapp.com/ WhatsApp Web".to_string())
            } else {
                Ok("{\"connected\":true}".to_string())
            }
        });
        let ctx = test_ctx(&dir, recording_runner(calls_log()), browse);
        let out = dispatch(&ctx, "waweb_status", &json!({}), "k1");
        assert!(!out.is_error, "{}", out.text);
        let v: Value = serde_json::from_str(&out.text).unwrap();
        assert_eq!(v["navegador"]["connected"], true);
        assert_eq!(v["pestana"]["id"], "whatsapp-web");
        assert_eq!(v["pestanasListadas"], 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn web_export_contacts_escribe_csv() {
        let dir = temp_dir("web-contacts");
        let browse: Runner = Arc::new(|args, _key| {
            if args.first() == Some(&"tabs") {
                return Ok("tabs ok".to_string());
            }
            Ok("Console:\n[{\"id\":\"1\",\"name\":\"Ana, la jefa\",\"phone\":\"300\"},{\"id\":\"2\",\"name\":\"Beto\",\"phone\":\"301\"}]".to_string())
        });
        let ctx = test_ctx(&dir, recording_runner(calls_log()), browse);
        let out = dispatch(&ctx, "waweb_export_contacts", &json!({"limit": 1}), "k1");
        assert!(!out.is_error, "{}", out.text);
        let csv_path = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().and_then(|e| e.to_str()) == Some("csv"))
            .expect("csv escrito");
        let csv = std::fs::read_to_string(csv_path).unwrap();
        assert!(csv.starts_with('\u{feff}'));
        assert!(csv.contains("id,name,phone"));
        assert!(csv.contains("\"Ana, la jefa\""));
        assert!(!csv.contains("Beto"), "limit 1 recorta");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn web_search_messages_concise() {
        let dir = temp_dir("web-search");
        let browse: Runner = Arc::new(|args, _key| {
            if args.first() == Some(&"tabs") {
                return Ok("ok".to_string());
            }
            Ok("Console:\n{\"consulta\":\"factura\",\"total\":1,\"coincidencias\":[{\"texto\":\"factura 42\",\"antes\":\"\",\"despues\":\"\"}]}".to_string())
        });
        let ctx = test_ctx(&dir, recording_runner(calls_log()), browse);
        let out = dispatch(
            &ctx,
            "waweb_search_messages",
            &json!({"to":"3001112233","query":"factura","response_format":"concise"}),
            "k1",
        );
        assert!(!out.is_error, "{}", out.text);
        assert!(out.text.contains("1 coincidencia(s) para \"factura\""));
        assert!(out.text.contains("1. factura 42"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn web_send_file_usa_stdin_para_archivos_grandes() {
        let dir = temp_dir("web-send-file");
        let big = dir.join("big.bin");
        std::fs::write(&big, vec![7u8; 20000]).unwrap();
        let small = dir.join("small.txt");
        std::fs::write(&small, b"hola").unwrap();

        let stdin_calls = Arc::new(Mutex::new(Vec::<(Vec<String>, usize)>::new()));
        let stdin: RunnerStdin = {
            let stdin_calls = stdin_calls.clone();
            Arc::new(move |args, input, _key| {
                stdin_calls
                    .lock()
                    .unwrap()
                    .push((args.iter().map(|s| s.to_string()).collect(), input.len()));
                Ok("ok".to_string())
            })
        };
        let browse_calls = calls_log();
        let ctx = test_ctx_full(
            &dir,
            recording_runner(calls_log()),
            recording_runner(browse_calls.clone()),
            stdin,
        );

        let out = dispatch(
            &ctx,
            "waweb_send_file",
            &json!({"to":"3001112233","path":big.to_string_lossy(),"dryRun":true}),
            "k1",
        );
        assert!(!out.is_error, "{}", out.text);
        {
            let sc = stdin_calls.lock().unwrap();
            assert_eq!(sc.len(), 1);
            assert_eq!(sc[0].0.join(" "), "execute --tab whatsapp-web --file -");
            assert!(sc[0].1 > 16000);
        }
        assert!(browse_calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.first().map(|s| s == "tabs").unwrap_or(false)));
        assert!(
            !browse_calls
                .lock()
                .unwrap()
                .iter()
                .any(|c| c.first().map(|s| s == "execute").unwrap_or(false)),
            "el script grande no va por --code"
        );

        let out = dispatch(
            &ctx,
            "waweb_send_file",
            &json!({"to":"3001112233","path":small.to_string_lossy(),"dryRun":true}),
            "k2",
        );
        assert!(!out.is_error, "{}", out.text);
        assert!(browse_calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.first().map(|s| s == "execute").unwrap_or(false)));
        assert_eq!(
            stdin_calls.lock().unwrap().len(),
            1,
            "el pequeño sigue por --code"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn web_reply_pasa_por_el_gate() {
        let dir = temp_dir("web-reply");
        let ctx = test_ctx(
            &dir,
            recording_runner(calls_log()),
            recording_runner(calls_log()),
        );
        let base = json!({"to":"3001112233","text":"hola"});
        let blocked = dispatch(&ctx, "waweb_reply", &base, "k1");
        assert!(blocked.is_error);
        assert!(blocked.text.contains("dryRun"));
        let mut dry = base;
        dry["dryRun"] = json!(true);
        let out = dispatch(&ctx, "waweb_reply", &dry, "k2");
        assert!(!out.is_error, "{}", out.text);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn open_chat_usa_uia_sin_llamar_a_powershell() {
        let dir = temp_dir("uia-open");
        let uia_calls = calls_log();
        let ps_calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            recording_uia(uia_calls.clone(), false),
        );
        let out = dispatch(&ctx, "wa_open_chat", &json!({ "to": "@Ejemplo1011" }), "k1");
        assert!(!out.is_error, "{}", out.text);
        assert_eq!(uia_calls.lock().unwrap()[0].join(" "), "open @Ejemplo1011");
        assert!(
            ps_calls.lock().unwrap().is_empty(),
            "no debe usar PowerShell"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn si_uia_falla_cae_a_powershell() {
        let dir = temp_dir("uia-fallback");
        let uia_calls = calls_log();
        let ps_calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            recording_uia(uia_calls.clone(), true),
        );
        let out = dispatch(&ctx, "wa_open_chat", &json!({ "to": "3001112233" }), "k1");
        assert!(!out.is_error, "{}", out.text);
        assert_eq!(uia_calls.lock().unwrap().len(), 1);
        assert_eq!(ps_calls.lock().unwrap()[0].join(" "), "open -To 3001112233");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn force_ps_salta_uia() {
        let dir = temp_dir("uia-force");
        let uia_calls = calls_log();
        let ps_calls = calls_log();
        let mut ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            recording_uia(uia_calls.clone(), false),
        );
        ctx.force_ps = true;
        let out = dispatch(&ctx, "wa_open_chat", &json!({ "to": "3001112233" }), "k1");
        assert!(!out.is_error, "{}", out.text);
        assert!(uia_calls.lock().unwrap().is_empty(), "no debe intentar UIA");
        assert_eq!(ps_calls.lock().unwrap()[0].join(" "), "open -To 3001112233");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn list_chats_usa_uia_y_cae_a_powershell() {
        let dir = temp_dir("uia-chats");
        let uia_calls = calls_log();
        let ps_calls = calls_log();
        let uia_out: Runner = {
            let uia_calls = uia_calls.clone();
            Arc::new(move |args, _key| {
                uia_calls
                    .lock()
                    .unwrap()
                    .push(args.iter().map(|s| s.to_string()).collect());
                Ok("Ana 4:15 PM\nBeto 10:05".to_string())
            })
        };
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            uia_out,
        );
        let out = dispatch(&ctx, "wa_list_chats", &json!({ "limit": 2 }), "k1");
        assert!(!out.is_error, "{}", out.text);
        assert!(out.text.contains("Ana 4:15 PM"));
        assert!(
            ps_calls.lock().unwrap().is_empty(),
            "no debe usar PowerShell"
        );
        assert_eq!(uia_calls.lock().unwrap()[0].join(" "), "chats 2 0");

        // Si UIA falla, PowerShell sigue respondiendo.
        let ps_fb = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_fb.clone()),
            recording_runner(calls_log()),
            recording_uia(calls_log(), true),
        );
        let out = dispatch(
            &ctx,
            "wa_list_chats",
            &json!({ "limit": 2, "offset": 4 }),
            "k2",
        );
        assert!(!out.is_error, "{}", out.text);
        assert_eq!(
            ps_fb.lock().unwrap()[0].join(" "),
            "chats -Limit 2 -Offset 4"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn search_chats_usa_uia_y_cae_a_powershell() {
        let dir = temp_dir("uia-search");
        let uia_calls = calls_log();
        let ps_calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            recording_uia(uia_calls.clone(), false),
        );
        let out = dispatch(&ctx, "wa_search_chats", &json!({ "to": "Ana" }), "k1");
        assert!(!out.is_error, "{}", out.text);
        assert_eq!(uia_calls.lock().unwrap()[0].join(" "), "search Ana");
        assert!(ps_calls.lock().unwrap().is_empty());

        let ps_fb = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_fb.clone()),
            recording_runner(calls_log()),
            recording_uia(calls_log(), true),
        );
        let out = dispatch(&ctx, "wa_search_chats", &json!({ "to": "Ana" }), "k2");
        assert!(!out.is_error, "{}", out.text);
        assert_eq!(ps_fb.lock().unwrap()[0].join(" "), "search -To Ana");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn open_app_y_status_usan_uia_sin_powershell() {
        let dir = temp_dir("uia-status");
        let uia_calls = calls_log();
        let ps_calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            recording_uia(uia_calls.clone(), false),
        );
        assert!(!dispatch(&ctx, "wa_open_app", &json!({}), "k1").is_error);
        let st = dispatch(&ctx, "wa_status", &json!({}), "k2");
        assert!(!st.is_error, "{}", st.text);
        assert!(st.text.contains("APP: uia ok"), "{}", st.text);
        assert!(
            ps_calls.lock().unwrap().is_empty(),
            "no debe usar PowerShell"
        );
        let log: Vec<String> = uia_calls
            .lock()
            .unwrap()
            .iter()
            .map(|c| c.join(" "))
            .collect();
        assert!(log.contains(&"openapp".to_string()), "{log:?}");
        assert!(log.contains(&"status".to_string()), "{log:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn download_media_y_read_con_scroll_usan_uia() {
        let dir = temp_dir("uia-media-read");
        let uia_calls = calls_log();
        let ps_calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            recording_uia(uia_calls.clone(), false),
        );
        let dl = dispatch(
            &ctx,
            "wa_download_media",
            &json!({ "to": "3001112233" }),
            "k1",
        );
        assert!(!dl.is_error, "{}", dl.text);
        let read = dispatch(
            &ctx,
            "wa_read_chat",
            &json!({ "to": "3001112233", "scroll": 2, "last": 5 }),
            "k2",
        );
        assert!(!read.is_error, "{}", read.text);
        let calls = uia_calls.lock().unwrap();
        assert_eq!(calls[0].join(" "), "downloadmedia 3001112233");
        assert_eq!(calls[1].join(" "), "read 3001112233 5 2");
        assert!(ps_calls.lock().unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn send_dryrun_por_uia_no_llama_a_powershell() {
        let dir = temp_dir("uia-send-dry");
        let uia_calls = calls_log();
        let ps_calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            recording_uia(uia_calls.clone(), false),
        );
        let out = dispatch(
            &ctx,
            "wa_send_text",
            &json!({ "to": "3001112233", "text": "hola", "dryRun": true }),
            "k1",
        );
        assert!(!out.is_error, "{}", out.text);
        assert_eq!(
            uia_calls.lock().unwrap()[0].join(" "),
            "send 3001112233 hola dry"
        );
        assert!(ps_calls.lock().unwrap().is_empty());
        assert!(
            ctx.state.lock().unwrap().contacts.is_empty(),
            "dryRun no registra envío"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn send_que_pudo_salir_no_se_reintenta_por_powershell() {
        let dir = temp_dir("uia-maybe-sent");
        let ps_calls = calls_log();
        let uia: Runner =
            Arc::new(|_args, _key| Err(format!("{} Enter falló", uia_app::MAYBE_SENT_PREFIX)));
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            uia,
        );
        let out = dispatch(
            &ctx,
            "wa_send_text",
            &json!({ "to": "3001112233", "text": "hola", "confirm": true }),
            "k1",
        );
        assert!(out.is_error);
        assert!(out.text.contains("pudo enviarse"));
        assert!(
            ps_calls.lock().unwrap().is_empty(),
            "no debe duplicar el envío"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn operaciones_de_chat_usan_uia_nativa() {
        let dir = temp_dir("uia-chat-ops");
        let uia_calls = calls_log();
        let ps_calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            recording_uia(uia_calls.clone(), false),
        );

        let out = dispatch(&ctx, "wa_mark_read", &json!({ "to": "3001112233" }), "k1");
        assert!(!out.is_error, "{}", out.text);
        let out = dispatch(&ctx, "wa_group_info", &json!({ "to": "@grupo" }), "k2");
        assert!(!out.is_error, "{}", out.text);
        let out = dispatch(
            &ctx,
            "wa_search_in_chat",
            &json!({ "to": "3001112233", "query": "factura", "limit": 5 }),
            "k3",
        );
        assert!(!out.is_error, "{}", out.text);

        let log: Vec<String> = uia_calls
            .lock()
            .unwrap()
            .iter()
            .map(|c| c.join(" "))
            .collect();
        assert!(log.contains(&"markread 3001112233".to_string()), "{log:?}");
        assert!(log.contains(&"groupinfo @grupo".to_string()), "{log:?}");
        assert!(
            log.contains(&"searchchat 3001112233 factura 5".to_string()),
            "{log:?}"
        );
        assert!(
            ps_calls.lock().unwrap().is_empty(),
            "no debe usar PowerShell"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn markread_cae_a_powershell_si_uia_falla() {
        let dir = temp_dir("uia-markread-fallback");
        let ps_calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            recording_uia(calls_log(), true),
        );
        let out = dispatch(&ctx, "wa_mark_read", &json!({ "to": "3001112233" }), "k1");
        assert!(!out.is_error, "{}", out.text);
        assert!(out.text.contains("Aviso"), "{}", out.text);
        assert_eq!(
            ps_calls.lock().unwrap()[0].join(" "),
            "markread -To 3001112233"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reply_usa_uia_y_respeta_el_gate() {
        let dir = temp_dir("uia-reply");
        let uia_calls = calls_log();
        let ps_calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            recording_uia(uia_calls.clone(), false),
        );

        let blocked = dispatch(
            &ctx,
            "wa_reply",
            &json!({"to":"3001112233","text":"hola"}),
            "k1",
        );
        assert!(blocked.is_error);
        assert!(
            uia_calls.lock().unwrap().is_empty(),
            "no debe ejecutar nada"
        );

        let dry = dispatch(
            &ctx,
            "wa_reply",
            &json!({"to":"3001112233","text":"hola","dryRun":true}),
            "k2",
        );
        assert!(!dry.is_error, "{}", dry.text);
        assert_eq!(
            uia_calls.lock().unwrap()[0].join(" "),
            "reply 3001112233 hola dry"
        );

        let real = dispatch(
            &ctx,
            "wa_reply",
            &json!({"to":"3001112233","text":"hola","confirm":true}),
            "k3",
        );
        assert!(!real.is_error, "{}", real.text);
        assert_eq!(
            uia_calls.lock().unwrap()[1].join(" "),
            "reply 3001112233 hola real"
        );
        // La verificación posterior lee el chat por PowerShell; nunca reenvía.
        let ps = ps_calls.lock().unwrap().clone();
        assert!(ps.iter().all(|c| c[0] == "read"), "{ps:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn forward_y_delete_nativos_con_gates() {
        let dir = temp_dir("uia-fwd-del");
        let uia_calls = calls_log();
        let ps_calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            recording_uia(uia_calls.clone(), false),
        );

        let fwd = dispatch(
            &ctx,
            "wa_forward",
            &json!({"to":"3001112233","target":"@destino","confirm":true}),
            "k1",
        );
        assert!(!fwd.is_error, "{}", fwd.text);
        assert_eq!(
            uia_calls.lock().unwrap()[0].join(" "),
            "forward 3001112233 @destino real"
        );

        let sin_confirmar = dispatch(&ctx, "wa_delete_message", &json!({"to":"3001112233"}), "k2");
        assert!(sin_confirmar.is_error);
        assert!(sin_confirmar.text.contains("confirmDelete"));

        let dry = dispatch(
            &ctx,
            "wa_delete_message",
            &json!({"to":"3001112233","confirmDelete":true,"dryRun":true}),
            "k3",
        );
        assert!(!dry.is_error, "{}", dry.text);
        assert_eq!(
            uia_calls.lock().unwrap()[1].join(" "),
            "delete 3001112233 dry"
        );

        let real = dispatch(
            &ctx,
            "wa_delete_message",
            &json!({"to":"3001112233","confirmDelete":true}),
            "k4",
        );
        assert!(!real.is_error, "{}", real.text);
        assert_eq!(
            uia_calls.lock().unwrap()[2].join(" "),
            "delete 3001112233 real"
        );
        assert!(ps_calls.lock().unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn forward_pasa_por_los_frenos_del_destinatario() {
        let dir = temp_dir("fwd-gates");
        let uia_calls = calls_log();
        let ps_calls = calls_log();
        let mut ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            recording_uia(uia_calls.clone(), false),
        );
        let fwd = |ctx: &Ctx, extra: Value| {
            let mut args = json!({ "to": "@origen", "target": "+57 300 111 2233" });
            for (k, v) in extra.as_object().unwrap() {
                args[k] = v.clone();
            }
            dispatch(ctx, "wa_forward", &args, "k1")
        };

        // Sin confirm ni dryRun, o con --no-send, no se toca WhatsApp.
        assert!(fwd(&ctx, json!({})).text.contains("bloqueado"));
        ctx.cfg.no_send = true;
        assert!(fwd(&ctx, json!({ "confirm": true }))
            .text
            .contains("--no-send"));
        ctx.cfg.no_send = false;
        assert!(uia_calls.lock().unwrap().is_empty());

        // dryRun comprueba el destino y no cuenta como envío.
        assert!(!fwd(&ctx, json!({ "dryRun": true })).is_error);
        assert_eq!(
            uia_calls.lock().unwrap()[0].join(" "),
            "forward @origen +573001112233 dry"
        );
        assert!(ctx.state.lock().unwrap().contacts.is_empty());

        // La lista blanca y el opt-out miran al destino, no al chat de origen.
        ctx.cfg.allowlist = vec!["@origen".to_string()];
        assert!(fwd(&ctx, json!({ "confirm": true }))
            .text
            .contains("lista blanca"));
        ctx.cfg.allowlist.clear();
        let optout = dir.join("wa-optout.json");
        assistant::optout_add(&optout, "3001112233").unwrap();
        assert!(fwd(&ctx, json!({ "confirm": true }))
            .text
            .contains("opt-out"));
        std::fs::remove_file(&optout).unwrap();
        assert_eq!(uia_calls.lock().unwrap().len(), 1);

        // El envío real se registra a nombre del destino y activa su cooldown.
        assert!(!fwd(&ctx, json!({ "confirm": true })).is_error);
        {
            let st = ctx.state.lock().unwrap();
            assert_eq!(st.contacts.len(), 1);
            assert!(st.contacts.contains_key("573001112233"));
        }
        assert!(fwd(&ctx, json!({ "confirm": true }))
            .text
            .contains("Cooldown"));
        assert!(ps_calls.lock().unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn whatsapp_se_usa_de_una_en_una() {
        let dir = temp_dir("exclusivo");
        let active = Arc::new(AtomicUsize::new(0));
        let max = Arc::new(AtomicUsize::new(0));
        let slow: Runner = {
            let (active, max) = (active.clone(), max.clone());
            Arc::new(move |_args, _key| {
                let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                max.fetch_max(now, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(30));
                active.fetch_sub(1, Ordering::SeqCst);
                Ok("ok".to_string())
            })
        };
        // Dos contextos sobre la misma carpeta: como dos agentes en procesos distintos.
        let ctxs: Vec<Ctx> = (0..2)
            .map(|_| test_ctx_uia(&dir, slow.clone(), slow.clone(), slow.clone()))
            .collect();
        for tool in ["wa_read_chat", "waweb_read_chat"] {
            max.store(0, Ordering::SeqCst);
            std::thread::scope(|s| {
                for i in 0..6 {
                    let ctx = &ctxs[i % 2];
                    s.spawn(move || {
                        let out = dispatch(ctx, tool, &json!({ "to": "Ana" }), &format!("k{i}"));
                        assert!(!out.is_error, "{}", out.text);
                    });
                }
            });
            assert_eq!(max.load(Ordering::SeqCst), 1, "{tool}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn peticion_cancelada_en_espera_no_se_ejecuta() {
        let dir = temp_dir("cancelada");
        let calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(calls.clone()),
            recording_runner(calls.clone()),
            recording_uia(calls.clone(), false),
        );
        cancel_request(&ctx, "k1");
        let args = json!({ "to": "Ana", "text": "hola", "confirm": true });
        for tool in ["wa_send_text", "waweb_send_text"] {
            assert!(dispatch(&ctx, tool, &args, "k1").text.contains("cancelada"));
        }
        assert!(calls.lock().unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn archivos_de_reglas_danados_bloquean_los_envios() {
        let dir = temp_dir("reglas-danadas");
        let calls = calls_log();
        let mut ctx = test_ctx(
            &dir,
            recording_runner(calls.clone()),
            recording_runner(calls.clone()),
        );
        let send = |ctx: &Ctx| {
            let args = json!({ "to": "3001112233", "text": "hola", "confirm": true });
            dispatch(ctx, "wa_send_text", &args, "k1")
        };
        ctx.cfg.problem = Some("wa-config.json ilegible: prueba".to_string());
        let out = send(&ctx);
        assert!(out.is_error);
        assert_eq!(out.code.as_deref(), Some("WA_CONFIG_INVALID"));
        ctx.cfg.problem = None;

        let optout = dir.join("wa-optout.json");
        std::fs::write(&optout, "[\"300111").unwrap();
        assert!(send(&ctx).text.contains("wa-optout.json ilegible"));
        assert!(dispatch(&ctx, "wa_optout_list", &json!({}), "k2").is_error);
        assert!(calls.lock().unwrap().is_empty());

        // Revisar sin enviar sigue permitido, y sin el archivo se envía normal.
        let dry = json!({ "to": "3001112233", "text": "hola", "dryRun": true });
        assert!(!dispatch(&ctx, "wa_send_text", &dry, "k3").is_error);
        std::fs::remove_file(&optout).unwrap();
        assert!(!send(&ctx).is_error);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn forward_nunca_cae_a_powershell() {
        let dir = temp_dir("fwd-sin-ps");
        let ps_calls = calls_log();
        let mut ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            recording_uia(calls_log(), true),
        );
        let args = json!({ "to": "@origen", "target": "@destino", "confirm": true });
        assert!(dispatch(&ctx, "wa_forward", &args, "k1").is_error);
        ctx.force_ps = true;
        assert!(dispatch(&ctx, "wa_forward", &args, "k2")
            .text
            .contains("UIA nativa"));
        assert!(ps_calls.lock().unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn delete_dryrun_nunca_cae_a_powershell() {
        let dir = temp_dir("uia-del-dry-fail");
        let ps_calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(ps_calls.clone()),
            recording_runner(calls_log()),
            recording_uia(calls_log(), true),
        );
        let out = dispatch(
            &ctx,
            "wa_delete_message",
            &json!({"to":"3001112233","confirmDelete":true,"dryRun":true}),
            "k1",
        );
        assert!(out.is_error);
        assert!(
            ps_calls.lock().unwrap().is_empty(),
            "un dryRun jamás debe borrar de verdad"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn campaign_queue(items: &[(&str, &str)]) -> Value {
        json!(items
            .iter()
            .map(|(contact, text)| json!({
                "contact": contact,
                "name": "Cliente",
                "text": text,
                "scheduledAt": "2000-01-01T00:00:00.000Z"
            }))
            .collect::<Vec<_>>())
    }

    #[test]
    fn campaign_send_exige_confirm_o_dryrun_y_cola() {
        let dir = temp_dir("campaign-gate");
        let uia_calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(calls_log()),
            recording_runner(calls_log()),
            recording_uia(uia_calls.clone(), false),
        );
        let blocked = dispatch(
            &ctx,
            "wa_campaign_send",
            &json!({"queue": campaign_queue(&[("3001112233", "hola")])}),
            "k1",
        );
        assert!(blocked.is_error);
        assert!(blocked.text.contains("dryRun"));
        assert!(uia_calls.lock().unwrap().is_empty());

        let empty = dispatch(
            &ctx,
            "wa_campaign_send",
            &json!({"queue": [], "dryRun": true}),
            "k2",
        );
        assert!(empty.is_error);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn campaign_send_dryrun_escribe_y_no_registra_estado() {
        let dir = temp_dir("campaign-dry");
        let uia_calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(calls_log()),
            recording_runner(calls_log()),
            recording_uia(uia_calls.clone(), false),
        );
        let out = dispatch(
            &ctx,
            "wa_campaign_send",
            &json!({
                "queue": campaign_queue(&[("3001112233", "hola"), ("3002223344", "hey")]),
                "dryRun": true
            }),
            "k1",
        );
        assert!(!out.is_error, "{}", out.text);
        assert!(out.text.contains("2 enviado(s)"), "{}", out.text);
        let calls = uia_calls.lock().unwrap().clone();
        assert_eq!(calls[0].join(" "), "send 3001112233 hola dry");
        assert_eq!(calls[1].join(" "), "send 3002223344 hey dry");
        assert!(!dir.join("campaign-state.json").exists());
        assert!(ctx.state.lock().unwrap().contacts.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn campaign_send_confirm_actualiza_estado_por_envio() {
        let dir = temp_dir("campaign-real");
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(calls_log()),
            recording_runner(calls_log()),
            recording_uia(calls_log(), false),
        );
        let out = dispatch(
            &ctx,
            "wa_campaign_send",
            &json!({
                "queue": campaign_queue(&[("3001112233", "hola"), ("3002223344", "hey")]),
                "confirm": true
            }),
            "k1",
        );
        assert!(!out.is_error, "{}", out.text);
        let st = crate::campaign::load_state(&dir.join("campaign-state.json"));
        assert_eq!(st.contacts.len(), 2);
        assert!(st.contacts.contains_key("3001112233"));
        assert_eq!(
            ctx.state.lock().unwrap().contacts.len(),
            2,
            "también cuenta en wa-state"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn campaign_send_para_al_fallar_y_devuelve_progreso_parcial() {
        let dir = temp_dir("campaign-fail");
        let exec = Arc::new(AtomicUsize::new(0));
        let uia: Runner = {
            let exec = exec.clone();
            Arc::new(move |args, _key| {
                if args.first() == Some(&"send") {
                    let n = exec.fetch_add(1, Ordering::SeqCst);
                    if n == 1 {
                        return Err("falló el segundo".to_string());
                    }
                }
                Ok("uia ok".to_string())
            })
        };
        let ctx = test_ctx_uia(
            &dir,
            Arc::new(|args: &[&str], _key: &str| {
                if args.first() == Some(&"send") {
                    Err("PowerShell también falló".to_string())
                } else {
                    Ok("ok".to_string())
                }
            }),
            recording_runner(calls_log()),
            uia,
        );
        let out = dispatch(
            &ctx,
            "wa_campaign_send",
            &json!({
                "queue": campaign_queue(&[
                    ("3001112233", "uno"), ("3002223344", "dos"), ("3003334455", "tres")
                ]),
                "confirm": true
            }),
            "k1",
        );
        assert!(out.is_error);
        assert!(out.text.contains("progreso parcial"), "{}", out.text);
        assert!(out.text.contains("1 enviado"), "{}", out.text);
        let st = crate::campaign::load_state(&dir.join("campaign-state.json"));
        assert_eq!(st.contacts.len(), 1, "solo el primero quedó registrado");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn campaign_send_respeta_lote_y_limite_diario() {
        let dir = temp_dir("campaign-batch");
        let uia_calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(calls_log()),
            recording_runner(calls_log()),
            recording_uia(uia_calls.clone(), false),
        );
        let contacts: Vec<String> = (0..12).map(|i| format!("30000000{i:02}")).collect();
        let items: Vec<(&str, &str)> = contacts.iter().map(|c| (c.as_str(), "hola")).collect();

        let out = dispatch(
            &ctx,
            "wa_campaign_send",
            &json!({"queue": campaign_queue(&items), "confirm": true}),
            "k1",
        );
        assert!(!out.is_error, "{}", out.text);
        assert_eq!(uia_calls.lock().unwrap().len(), 10, "máximo 10 por lote");

        // Ya salieron 10 hoy: con maxPerDay 10 un lote nuevo no envía nada.
        let nuevos: Vec<String> = (12..15).map(|i| format!("30000000{i:02}")).collect();
        let items2: Vec<(&str, &str)> = nuevos.iter().map(|c| (c.as_str(), "hola")).collect();
        let out2 = dispatch(
            &ctx,
            "wa_campaign_send",
            &json!({"queue": campaign_queue(&items2), "confirm": true, "maxPerDay": 10}),
            "k2",
        );
        assert!(!out2.is_error, "{}", out2.text);
        assert!(out2.text.contains("límite diario"), "{}", out2.text);
        assert_eq!(uia_calls.lock().unwrap().len(), 10);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn campaign_send_para_si_la_espera_supera_el_maximo() {
        let dir = temp_dir("campaign-wait");
        let uia_calls = calls_log();
        let ctx = test_ctx_uia(
            &dir,
            recording_runner(calls_log()),
            recording_runner(calls_log()),
            recording_uia(uia_calls.clone(), false),
        );
        let future = json!([{
            "contact": "3001112233", "text": "hola",
            "scheduledAt": "2999-01-01T00:00:00.000Z"
        }]);
        let out = dispatch(
            &ctx,
            "wa_campaign_send",
            &json!({"queue": future, "confirm": true, "maxWaitSeconds": 1}),
            "k1",
        );
        assert!(!out.is_error, "{}", out.text);
        assert!(out.text.contains("no enviado"), "{}", out.text);
        assert!(uia_calls.lock().unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn auditoria_cifrada_con_dpapi_y_descifrable_desde_tail() {
        let dir = temp_dir("audit-enc");
        let mut ctx = test_ctx(
            &dir,
            recording_runner(calls_log()),
            recording_runner(calls_log()),
        );
        ctx.cfg.audit.encrypt = true;
        audit(
            &ctx,
            json!({ "tool": "wa_send_text", "to": "+573001234567", "marca": "secreta" }),
        );
        let raw = std::fs::read_to_string(dir.join("whatsapp-mcp-audit.jsonl")).unwrap();
        assert!(!raw.contains("secreta"), "no debe quedar en claro: {raw}");
        assert!(
            !raw.contains("3001234567"),
            "no debe quedar el número: {raw}"
        );
        let plain = crate::audit_crypto::decrypt_line(raw.lines().next().unwrap()).unwrap();
        assert!(plain.contains("secreta") && plain.contains("3001234567"));

        let tail = dispatch(&ctx, "wa_audit_tail", &json!({}), "k1");
        assert!(tail.text.contains("secreta"), "{}", tail.text);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
