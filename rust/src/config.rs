//! config - wa-config.json con valores por defecto y coerción de tipos.

use serde_json::Value;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct QuietHours {
    pub enabled: bool,
    pub start: i32,
    pub end: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Timeouts {
    pub app_ms: u64,
    pub browse_ms: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AuditCfg {
    pub max_bytes: u64,
    pub keep_files: usize,
    /// `audit.encrypt`: cifra cada línea de la auditoría con DPAPI de usuario.
    pub encrypt: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// `wa-config.json` existe pero no se entiende: los envíos reales se bloquean,
    /// porque la lista blanca y los límites quedarían desactivados sin avisar.
    pub problem: Option<String>,
    pub allowlist: Vec<String>,
    pub allowed_roots: Vec<String>,
    pub cooldown_hours_per_contact: f64,
    pub daily_limit_per_contact: i64,
    pub min_send_interval_ms: u64,
    pub quiet_hours: QuietHours,
    pub timeouts: Timeouts,
    pub audit: AuditCfg,
    /// `--no-send` / `WA_NO_SEND=1`: bloquea envíos reales aunque vengan confirmados.
    pub no_send: bool,
    /// `privacyMode` en wa-config.json: enmascara números de contacto en la auditoría.
    pub privacy_mode: bool,
    /// `wawebMaxFileBytes`: tamaño máximo para waweb_send_file (el archivo se incrusta en el script).
    pub waweb_max_file_bytes: u64,
    /// `readOnly` / `--read-only` / `WA_READ_ONLY=1`: solo leer; nada que cambie WhatsApp.
    pub read_only: bool,
    /// `exports.encrypt`: cifra con DPAPI los chats exportados.
    pub exports_encrypt: bool,
    /// `exports.keepDays`: borra las exportaciones más antiguas (0 = no borrar).
    pub exports_keep_days: u64,
    /// `transcribe`: programa local que convierte audio en texto y sus argumentos.
    pub transcribe: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            problem: None,
            allowlist: Vec::new(),
            allowed_roots: Vec::new(),
            // Sin espera: con 6 h no se podía mantener una conversación. El límite diario
            // sigue activo y las campañas tienen su propia espera de días.
            cooldown_hours_per_contact: 0.0,
            daily_limit_per_contact: 30,
            min_send_interval_ms: 2000,
            quiet_hours: QuietHours {
                enabled: false,
                start: 20,
                end: 7,
            },
            timeouts: Timeouts {
                app_ms: 180_000,
                browse_ms: 180_000,
            },
            audit: AuditCfg {
                max_bytes: 5_242_880,
                keep_files: 3,
                encrypt: false,
            },
            no_send: false,
            privacy_mode: false,
            waweb_max_file_bytes: 16 * 1024 * 1024,
            read_only: false,
            exports_encrypt: false,
            exports_keep_days: 0,
            transcribe: Vec::new(),
        }
    }
}

/// Raíz del repo: WA_ROOT, o el cwd, o se busca hacia arriba desde el ejecutable
/// hasta encontrar `wa.ps1` (donde viven wa.ps1, wa-config.json y audit/).
pub fn root_dir() -> PathBuf {
    if let Ok(v) = std::env::var("WA_ROOT") {
        return PathBuf::from(v);
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    if cwd.join("wa.ps1").exists() {
        return cwd;
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        for _ in 0..6 {
            if dir.join("wa.ps1").exists() {
                return dir;
            }
            if !dir.pop() {
                break;
            }
        }
    }
    cwd
}

pub fn config_path() -> PathBuf {
    root_dir().join("wa-config.json")
}

/// Lee el JSON de configuración y su problema, si lo hay. Sin archivo: `(Null, None)`.
pub fn read(path: &std::path::Path) -> (Value, Option<String>) {
    let bad = |why: String| Some(format!("wa-config.json ilegible: {why}"));
    let txt = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Value::Null, None),
        Err(e) => return (Value::Null, bad(e.to_string())),
    };
    match serde_json::from_str::<Value>(txt.trim_start_matches('\u{feff}')) {
        Ok(v) if v.is_object() => {
            let problem = wrong_type(&v).and_then(bad);
            (v, problem)
        }
        Ok(_) => (Value::Null, bad("no es un objeto JSON".to_string())),
        Err(e) => (Value::Null, bad(e.to_string())),
    }
}

/// Primera regla de envío con un tipo equivocado (se ignoraría en silencio).
fn wrong_type(root: &Value) -> Option<String> {
    let texts = |v: &Value| {
        v.as_array()
            .map(|a| a.iter().all(Value::is_string))
            .unwrap_or(false)
    };
    type Rule<'a> = (&'a str, &'a dyn Fn(&Value) -> bool, &'a str);
    let rules: [Rule; 13] = [
        ("/allowlist", &texts, "una lista de textos"),
        ("/allowedRoots", &texts, "una lista de textos"),
        ("/cooldownHoursPerContact", &Value::is_number, "un número"),
        ("/dailyLimitPerContact", &Value::is_i64, "un número entero"),
        ("/minSendIntervalMs", &Value::is_u64, "un entero positivo"),
        ("/quietHours", &Value::is_object, "un objeto"),
        ("/quietHours/enabled", &Value::is_boolean, "true o false"),
        ("/quietHours/start", &Value::is_i64, "una hora entera"),
        ("/quietHours/end", &Value::is_i64, "una hora entera"),
        ("/readOnly", &Value::is_boolean, "true o false"),
        ("/privacyMode", &Value::is_boolean, "true o false"),
        ("/audit/encrypt", &Value::is_boolean, "true o false"),
        ("/transcribe", &texts, "una lista de textos"),
    ];
    rules.iter().find_map(|(path, valid, expected)| {
        let v = root.pointer(path)?;
        (!valid(v)).then(|| {
            let key = path[1..].replace('/', ".");
            format!("\"{key}\" debe ser {expected}")
        })
    })
}

/// Opción activada por variable de entorno (1/true/yes/on) o argumento.
pub fn flag(env: &str, arg: &str) -> bool {
    let on = |v: String| {
        matches!(
            v.trim().to_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    };
    std::env::var(env).map(on).unwrap_or(false) || std::env::args().any(|a| a == arg)
}

/// Configuración vigente, que se relee sin reiniciar el servidor.
///
/// Cada cambio del archivo deja en memoria la versión anterior (unos cientos de bytes):
/// a cambio, una operación en curso conserva la suya y leerla no necesita bloqueos.
pub struct Live {
    current: std::sync::RwLock<&'static Config>,
    from_disk: bool,
}

impl Live {
    /// — `from_disk`: si [`Live::refresh`] debe releer `wa-config.json`.
    pub fn new(cfg: Config, from_disk: bool) -> Self {
        Live {
            current: std::sync::RwLock::new(Box::leak(Box::new(cfg))),
            from_disk,
        }
    }

    /// Relee el archivo y aplica los cambios, si los hay.
    pub fn refresh(&self) {
        if self.from_disk {
            self.set(load());
        }
    }

    fn set(&self, cfg: Config) {
        if cfg != **self {
            *self.current.write().unwrap_or_else(|e| e.into_inner()) = Box::leak(Box::new(cfg));
        }
    }

    #[cfg(test)]
    pub fn edit(&self, f: impl FnOnce(&mut Config)) {
        let mut cfg = (**self).clone();
        f(&mut cfg);
        self.set(cfg);
    }
}

impl std::ops::Deref for Live {
    type Target = Config;
    fn deref(&self) -> &Config {
        *self.current.read().unwrap_or_else(|e| e.into_inner())
    }
}

/// Carpetas desde las que se pueden enviar archivos. Sin `allowedRoots` son las personales
/// habituales y `media/`; con `"*"`, cualquiera (`None`).
pub fn file_roots(cfg: &Config) -> Option<Vec<PathBuf>> {
    if cfg.allowed_roots.iter().any(|r| r.trim() == "*") {
        return None;
    }
    if !cfg.allowed_roots.is_empty() {
        return Some(cfg.allowed_roots.iter().map(PathBuf::from).collect());
    }
    let mut out = vec![root_dir().join("media")];
    for var in ["USERPROFILE", "HOME", "OneDrive"] {
        let Ok(home) = std::env::var(var) else {
            continue;
        };
        for dir in [
            "Documents",
            "Documentos",
            "Desktop",
            "Escritorio",
            "Downloads",
            "Descargas",
            "Pictures",
            "Imágenes",
            "Videos",
            "Vídeos",
            "Music",
            "Música",
        ] {
            let p = PathBuf::from(&home).join(dir);
            if p.is_dir() && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    Some(out)
}

/// Lee `wa-config.json` sobre los defaults, coercionando y acotando cada campo.
///
/// — Ensures: `daily_limit_per_contact >= 1`, `cooldown_hours_per_contact >= 0`,
/// horas de silencio en `[0, 23]`, timeouts y topes de auditoría por encima de
/// cero — sea cual sea el contenido del JSON (inválido → defaults y `problem`).
pub fn load() -> Config {
    let (raw, problem) = read(&config_path());
    let mut cfg = Config {
        problem,
        ..Config::default()
    };
    if let Some(v) = raw.get("allowlist").and_then(Value::as_array) {
        cfg.allowlist = v
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect();
    }
    if let Some(v) = raw.get("allowedRoots").and_then(Value::as_array) {
        cfg.allowed_roots = v
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect();
    }
    if let Some(v) = raw.get("cooldownHoursPerContact").and_then(Value::as_f64) {
        cfg.cooldown_hours_per_contact = v.max(0.0);
    }
    if let Some(v) = raw.get("dailyLimitPerContact").and_then(Value::as_i64) {
        cfg.daily_limit_per_contact = v.max(1);
    }
    if let Some(v) = raw.get("minSendIntervalMs").and_then(Value::as_u64) {
        cfg.min_send_interval_ms = v;
    }
    if let Some(q) = raw.get("quietHours") {
        if let Some(v) = q.get("enabled").and_then(Value::as_bool) {
            cfg.quiet_hours.enabled = v;
        }
        if let Some(v) = q.get("start").and_then(Value::as_i64) {
            cfg.quiet_hours.start = v.clamp(0, 23) as i32;
        }
        if let Some(v) = q.get("end").and_then(Value::as_i64) {
            cfg.quiet_hours.end = v.clamp(0, 23) as i32;
        }
    }
    if let Some(t) = raw.get("timeouts") {
        if let Some(v) = t.get("appMs").and_then(Value::as_u64) {
            cfg.timeouts.app_ms = v.max(1000);
        }
        if let Some(v) = t.get("browseMs").and_then(Value::as_u64) {
            cfg.timeouts.browse_ms = v.max(1000);
        }
    }
    if let Some(t) = raw.get("audit") {
        if let Some(v) = t.get("maxBytes").and_then(Value::as_u64) {
            cfg.audit.max_bytes = v.max(1024);
        }
        if let Some(v) = t.get("keepFiles").and_then(Value::as_u64) {
            cfg.audit.keep_files = v.max(1) as usize;
        }
        if let Some(v) = t.get("encrypt").and_then(Value::as_bool) {
            cfg.audit.encrypt = v;
        }
    }
    if let Some(v) = raw.get("privacyMode").and_then(Value::as_bool) {
        cfg.privacy_mode = v;
    }
    if let Some(v) = raw.get("wawebMaxFileBytes").and_then(Value::as_u64) {
        cfg.waweb_max_file_bytes = v.max(1024);
    }
    if let Some(v) = raw.pointer("/exports/encrypt").and_then(Value::as_bool) {
        cfg.exports_encrypt = v;
    }
    if let Some(v) = raw.pointer("/exports/keepDays").and_then(Value::as_u64) {
        cfg.exports_keep_days = v;
    }
    if let Some(v) = raw.get("transcribe").and_then(Value::as_array) {
        cfg.transcribe = v
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect();
    }
    cfg.read_only = raw.get("readOnly").and_then(Value::as_bool) == Some(true)
        || flag("WA_READ_ONLY", "--read-only");
    // Bloqueo de envíos reales por bandera de línea de comandos o variable de entorno.
    cfg.no_send = flag("WA_NO_SEND", "--no-send");
    debug_assert!(cfg.daily_limit_per_contact >= 1);
    debug_assert!(cfg.cooldown_hours_per_contact >= 0.0);
    debug_assert!((0..=23).contains(&cfg.quiet_hours.start));
    debug_assert!((0..=23).contains(&cfg.quiet_hours.end));
    debug_assert!(cfg.timeouts.app_ms >= 1000 && cfg.timeouts.browse_ms >= 1000);
    debug_assert!(cfg.audit.max_bytes >= 1024 && cfg.audit.keep_files >= 1);
    cfg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configuracion_danada_se_detecta() {
        let path = std::env::temp_dir().join(format!("wa-config-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        assert_eq!(
            read(&path),
            (Value::Null, None),
            "sin archivo no hay problema"
        );

        let ejemplo =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../wa-config.example.json");
        assert_eq!(read(&ejemplo).1, None);
        std::fs::write(&path, "\u{feff}{\"allowlist\":[\"Ana\"]}").unwrap();
        assert_eq!(read(&path).1, None, "el BOM del Bloc de notas se acepta");

        for bad in [
            "",
            "{\"allowlist\":[\"Ana\"",
            "[]",
            "{\"allowlist\":\"Ana\"}",
            "{\"allowlist\":[3001112233]}",
            "{\"dailyLimitPerContact\":\"5\"}",
            "{\"quietHours\":{\"enabled\":\"true\"}}",
        ] {
            std::fs::write(&path, bad).unwrap();
            let problem = read(&path)
                .1
                .unwrap_or_else(|| panic!("no detectado: {bad}"));
            assert!(problem.starts_with("wa-config.json ilegible"), "{problem}");
        }
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn configuracion_viva_y_carpetas() {
        let live = Live::new(Config::default(), false);
        let before: &Config = &live;
        live.edit(|c| c.read_only = true);
        assert!(live.read_only && !before.read_only);

        // Sin configurar hay límite; "*" lo quita; una lista propia lo sustituye.
        assert!(file_roots(&live).unwrap()[0].ends_with("media"));
        live.edit(|c| c.allowed_roots = vec!["/datos".into()]);
        assert_eq!(file_roots(&live).unwrap(), vec![PathBuf::from("/datos")]);
        live.edit(|c| c.allowed_roots = vec!["*".into()]);
        assert_eq!(file_roots(&live), None);
    }
}
