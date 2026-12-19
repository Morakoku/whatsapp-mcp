//! config - wa-config.json con valores por defecto y coerción de tipos.

use serde_json::Value;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct QuietHours {
    pub enabled: bool,
    pub start: i32,
    pub end: i32,
}

#[derive(Clone, Debug)]
pub struct Timeouts {
    pub app_ms: u64,
    pub browse_ms: u64,
}

#[derive(Clone, Debug)]
pub struct AuditCfg {
    pub max_bytes: u64,
    pub keep_files: usize,
    /// `audit.encrypt`: cifra cada línea de la auditoría con DPAPI de usuario.
    pub encrypt: bool,
}

#[derive(Clone, Debug)]
pub struct Config {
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
}

impl Default for Config {
    fn default() -> Self {
        Config {
            allowlist: Vec::new(),
            allowed_roots: Vec::new(),
            cooldown_hours_per_contact: 6.0,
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

/// Lee `wa-config.json` sobre los defaults, coercionando y acotando cada campo.
///
/// — Ensures: `daily_limit_per_contact >= 1`, `cooldown_hours_per_contact >= 0`,
/// horas de silencio en `[0, 23]`, timeouts y topes de auditoría por encima de
/// cero — sea cual sea el contenido del JSON (inválido → defaults).
pub fn load() -> Config {
    let mut cfg = Config::default();
    let raw: Value = std::fs::read_to_string(config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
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
    // Bloqueo de envíos reales por bandera de línea de comandos o variable de entorno.
    let env_no_send = std::env::var("WA_NO_SEND")
        .map(|v| {
            matches!(
                v.trim().to_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false);
    let arg_no_send = std::env::args().any(|a| a == "--no-send");
    cfg.no_send = env_no_send || arg_no_send;
    debug_assert!(cfg.daily_limit_per_contact >= 1);
    debug_assert!(cfg.cooldown_hours_per_contact >= 0.0);
    debug_assert!((0..=23).contains(&cfg.quiet_hours.start));
    debug_assert!((0..=23).contains(&cfg.quiet_hours.end));
    debug_assert!(cfg.timeouts.app_ms >= 1000 && cfg.timeouts.browse_ms >= 1000);
    debug_assert!(cfg.audit.max_bytes >= 1024 && cfg.audit.keep_files >= 1);
    cfg
}
