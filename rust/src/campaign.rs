//! campaign - planificador de campañas de reactivación de WhatsApp (equivalente a `campaign.js`).
//!
//! Regla de oro: SOLO se escribe a clientes que ya escribieron antes; escribir a
//! números nuevos sería spam. El planificador es puro: no envía nada, solo
//! produce la cola (`queue`), los rechazos (`rejected`) y las estadísticas (`stats`).
//!
//! Fechas sin dependencias nuevas: [`DateTime`] guarda milisegundos desde epoch
//! (instante absoluto) y convierte a hora local con el offset del sistema
//! (Windows: `kernel32`; otras plataformas: UTC). El offset se calcula una vez
//! por proceso, así que un plan que cruce un cambio de horario de verano puede
//! desviarse una hora (ver notas en el README del crate).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::humanizer::Lcg;
use crate::util::{clamp_int, normalize_to, resolve_media};

/// Milisegundos de un día.
pub const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Plantilla de ejemplo (igual que `DEFAULT_TEMPLATE` del JS).
pub const DEFAULT_TEMPLATE: &str =
    "Hola {nombre}, ¿cómo estás? Te escribo por {tema}. Han pasado {dias} días desde tu último mensaje; ¿quieres que lo retomemos?";

// --- Aritmética de fechas (algoritmo civil de Hinnant, sin dependencias) ---

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Días desde 1970-01-01 para una fecha civil.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64; // [0, 399]
    let mp = (if month > 2 { month - 3 } else { month + 9 }) as u64;
    let doy = (153 * mp + 2) / 5 + day as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Fecha civil (año, mes, día) para días desde 1970-01-01.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month_raw = if mp < 10 { mp + 3 } else { mp - 9 };
    let month = month_raw as u32;
    (if month <= 2 { y + 1 } else { y }, month, day)
}

/// Partes de una fecha/hora en el reloj de pared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateParts {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub millisecond: u32,
}

fn parts_from_ms(ms: i64) -> DateParts {
    let days = ms.div_euclid(DAY_MS);
    let rem = ms.rem_euclid(DAY_MS);
    let (year, month, day) = civil_from_days(days);
    DateParts {
        year,
        month,
        day,
        hour: (rem / 3_600_000) as u32,
        minute: ((rem / 60_000) % 60) as u32,
        second: ((rem / 1000) % 60) as u32,
        millisecond: (rem % 1000) as u32,
    }
}

// --- Offset local del sistema ---

/// Offset local en milisegundos respecto a UTC, calculado una vez por proceso.
fn local_offset_ms() -> i64 {
    static OFFSET: OnceLock<i64> = OnceLock::new();
    *OFFSET.get_or_init(compute_local_offset_ms)
}

#[cfg(windows)]
fn compute_local_offset_ms() -> i64 {
    let (local_ms, utc_ms) = win_time::local_and_utc_ms();
    let diff = local_ms - utc_ms;
    // Las dos lecturas no son atómicas: redondeamos a minutos.
    let rounded = ((diff as f64) / 60_000.0).round() as i64 * 60_000;
    rounded.clamp(-14 * 3_600_000, 14 * 3_600_000)
}

#[cfg(not(windows))]
fn compute_local_offset_ms() -> i64 {
    0
}

#[cfg(windows)]
mod win_time {
    use super::{days_from_civil, DAY_MS};

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    #[allow(dead_code)] // day_of_week existe solo por el layout de SYSTEMTIME.
    struct WinSystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(lp_system_time: *mut WinSystemTime);
        fn GetSystemTime(lp_system_time: *mut WinSystemTime);
    }

    fn to_ms(t: &WinSystemTime) -> i64 {
        let days = days_from_civil(t.year as i64, t.month as u32, t.day as u32);
        days * DAY_MS
            + ((t.hour as i64 * 60 + t.minute as i64) * 60 + t.second as i64) * 1000
            + t.milliseconds as i64
    }

    /// (hora local del reloj de pared, hora UTC) en milisegundos desde epoch.
    pub fn local_and_utc_ms() -> (i64, i64) {
        let mut local = WinSystemTime::default();
        let mut utc = WinSystemTime::default();
        unsafe {
            GetLocalTime(&mut local);
            GetSystemTime(&mut utc);
        }
        (to_ms(&local), to_ms(&utc))
    }
}

// --- Fechas ---

/// Instante absoluto: milisegundos desde epoch (1970-01-01T00:00:00Z).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime {
    pub ms: i64,
}

impl DateTime {
    pub fn from_millis(ms: i64) -> Self {
        DateTime { ms }
    }

    /// Ahora según el reloj del sistema.
    pub fn now() -> Self {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        DateTime { ms }
    }

    /// Construye desde hora local del reloj de pared (como `new Date(y, m, d, h, min, s)`).
    pub fn from_local(
        year: i64,
        month: u32,
        day: u32,
        hour: u32,
        minute: u32,
        second: u32,
    ) -> Self {
        let days = days_from_civil(year, month, day);
        let wall_ms =
            days * DAY_MS + (hour as i64 * 3600 + minute as i64 * 60 + second as i64) * 1000;
        DateTime {
            ms: wall_ms - local_offset_ms(),
        }
    }

    /// Partes en hora local.
    pub fn local_parts(&self) -> DateParts {
        parts_from_ms(self.ms + local_offset_ms())
    }

    /// Clave de día local `YYYY-M-D` (sin ceros a la izquierda, como el JS).
    pub fn local_day_key(&self) -> String {
        let p = self.local_parts();
        format!("{}-{}-{}", p.year, p.month, p.day)
    }

    /// Minutos desde medianoche en hora local.
    pub fn minutes_of_day(&self) -> i32 {
        let p = self.local_parts();
        (p.hour * 60 + p.minute) as i32
    }

    pub fn add_ms(&self, ms: i64) -> Self {
        DateTime { ms: self.ms + ms }
    }

    pub fn add_minutes(&self, minutes: i64) -> Self {
        self.add_ms(minutes * 60_000)
    }

    /// ISO-8601 en UTC con milisegundos, como `Date.prototype.toISOString`.
    pub fn to_iso_utc(&self) -> String {
        let p = parts_from_ms(self.ms);
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
            p.year, p.month, p.day, p.hour, p.minute, p.second, p.millisecond
        )
    }

    /// Interpreta ISO-8601 (`YYYY-MM-DD[ T]HH:MM[:SS[.mmm]][Z|±HH:MM]`).
    ///
    /// - Con `Z` u offset explícito: instante absoluto.
    /// - Sin offset: hora local del reloj de pared (como `new Date('...T09:00')`).
    /// - Solo fecha (`2026-01-15`): medianoche UTC (peculiaridad de `Date.parse`).
    pub fn parse(input: &str) -> Option<DateTime> {
        let text = input.trim();
        if text.is_empty() {
            return None;
        }
        let (date_part, time_part) = match text.find(['T', ' ']) {
            Some(i) => (&text[..i], Some(text[i + 1..].trim())),
            None => (text, None),
        };
        let mut dp = date_part.split('-');
        let year: i64 = dp.next()?.parse().ok()?;
        let month: u32 = dp.next()?.parse().ok()?;
        let day: u32 = dp.next()?.parse().ok()?;
        if dp.next().is_some()
            || !(1..=12).contains(&month)
            || day == 0
            || day > days_in_month(year, month)
        {
            return None;
        }
        // Acota el año para que la aritmética en milisegundos no desborde i64
        // (con |año| <= 1e8 el peor caso queda holgado dentro del rango).
        if !(-100_000_000..=100_000_000).contains(&year) {
            return None;
        }
        let days = days_from_civil(year, month, day);
        let time_str = match time_part {
            Some(t) if !t.is_empty() => t,
            _ => return Some(DateTime::from_millis(days * DAY_MS)),
        };

        let (time_core, offset_min) = split_offset(time_str);
        let mut tp = time_core.split(':');
        let hour: u32 = tp.next()?.parse().ok()?;
        let minute: u32 = match tp.next() {
            Some(m) => m.parse().ok()?,
            None => 0,
        };
        let sec_raw = tp.next().unwrap_or("0");
        if tp.next().is_some() {
            return None;
        }
        let (sec_str, frac) = match sec_raw.split_once('.') {
            Some((a, b)) => (a, Some(b)),
            None => (sec_raw, None),
        };
        let second: u32 = sec_str.parse().ok()?;
        let millis: u32 = frac
            .map(|f| {
                let digits: String = f.chars().take(9).filter(|c| c.is_ascii_digit()).collect();
                if digits.is_empty() {
                    return 0;
                }
                let v: f64 = format!("0.{}", digits).parse().unwrap_or(0.0);
                (v * 1000.0).round() as u32
            })
            .unwrap_or(0);
        if hour > 23 || minute > 59 || second > 59 {
            return None;
        }

        let wall_ms = days * DAY_MS
            + (hour as i64 * 3600 + minute as i64 * 60 + second as i64) * 1000
            + millis as i64;
        let ms = match offset_min {
            Some(off) => wall_ms - off * 60_000,
            None => wall_ms - local_offset_ms(),
        };
        Some(DateTime::from_millis(ms))
    }
}

/// Separa el sufijo de offset (`Z`, `+HH:MM`, `-HHMM`...) del resto de la hora.
fn split_offset(s: &str) -> (&str, Option<i64>) {
    let t = s.trim();
    if t.ends_with('Z') || t.ends_with('z') {
        return (&t[..t.len() - 1], Some(0));
    }
    if let Some(pos) = t.rfind(['+', '-']) {
        let sign = if t[pos..].starts_with('-') { -1 } else { 1 };
        let off = &t[pos + 1..];
        // Cortar por caracteres, no por bytes: "1é2" tiene 4 bytes pero 3 chars.
        let (h, m): (String, String) = match off.split_once(':') {
            Some((h, m)) => (h.to_string(), m.to_string()),
            None => {
                let cs: Vec<char> = off.chars().collect();
                if cs.len() == 4 {
                    (cs[..2].iter().collect(), cs[2..].iter().collect())
                } else {
                    (off.to_string(), "0".to_string())
                }
            }
        };
        match (h.parse::<i64>(), m.parse::<i64>()) {
            (Ok(h), Ok(m)) if h <= 23 && m <= 59 => (&t[..pos], Some(sign * (h * 60 + m))),
            _ => (t, None),
        }
    } else {
        (t, None)
    }
}

// --- Marcas de tiempo flexibles (equivalente a `toDate` del JS) ---

/// Fecha como texto ISO o número (segundos si es < 1e12; si no, milisegundos).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Timestamp {
    Number(f64),
    Text(String),
}

impl Timestamp {
    pub fn to_datetime(&self) -> Option<DateTime> {
        match self {
            Timestamp::Number(n) => {
                if !n.is_finite() {
                    return None;
                }
                let ms = if *n < 1e12 { *n * 1000.0 } else { *n };
                Some(DateTime::from_millis(ms.trunc() as i64))
            }
            Timestamp::Text(s) => DateTime::parse(s),
        }
    }
}

// --- Opciones ---

/// Hora como número (horas) o texto (`"HH:MM"`, `"9"`), como `toMinutes` del JS.
#[derive(Debug, Clone, PartialEq)]
pub enum HourValue {
    Number(f64),
    Text(String),
}

impl From<&str> for HourValue {
    fn from(s: &str) -> Self {
        HourValue::Text(s.to_string())
    }
}

impl From<f64> for HourValue {
    fn from(n: f64) -> Self {
        HourValue::Number(n)
    }
}

/// Convierte una hora a minutos desde medianoche.
fn to_minutes(value: &HourValue, def: i32) -> i32 {
    match value {
        HourValue::Number(n) => {
            if !n.is_finite() {
                return def;
            }
            (n.trunc() * 60.0).clamp(0.0, (24 * 60 - 1) as f64) as i32
        }
        HourValue::Text(s) => {
            let t = s.trim();
            let (h_str, m_str) = match t.split_once(':') {
                Some((h, m)) => (h, Some(m)),
                None => (t, None),
            };
            let h_ok =
                !h_str.is_empty() && h_str.len() <= 2 && h_str.chars().all(|c| c.is_ascii_digit());
            let m_ok = m_str
                .map(|m| m.len() == 2 && m.chars().all(|c| c.is_ascii_digit()))
                .unwrap_or(true);
            if !h_ok || !m_ok {
                return def;
            }
            let h = h_str.parse::<i32>().unwrap_or(0).clamp(0, 23);
            let m = m_str
                .map(|m| m.parse::<i32>().unwrap_or(0))
                .unwrap_or(0)
                .clamp(0, 59);
            h * 60 + m
        }
    }
}

/// Horas de silencio (no se envía dentro de la ventana `start..end`).
#[derive(Debug, Clone, PartialEq)]
pub struct QuietHours {
    pub enabled: bool,
    pub start: HourValue,
    pub end: HourValue,
}

impl Default for QuietHours {
    fn default() -> Self {
        QuietHours {
            enabled: true,
            start: HourValue::Number(20.0),
            end: HourValue::Number(8.0),
        }
    }
}

/// Opciones de planificación; `Default` reproduce `DEFAULTS` del JS.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub template: String,
    /// Plantillas alternativas (variación anti-bot); si hay, se elige una al azar.
    pub variants: Vec<String>,
    /// Días mínimos entre campañas al mismo contacto.
    pub cooldown_days: f64,
    /// Máximo de mensajes de campaña por día (incluye los ya enviados hoy).
    pub max_per_day: i64,
    pub quiet_hours: QuietHours,
    /// Pausa mínima entre envíos.
    pub min_gap_seconds: f64,
    /// Pausa máxima entre envíos.
    pub max_gap_seconds: f64,
    /// Hora a la que puede empezar la ventana diaria.
    pub daily_window_start: HourValue,
    /// Carpeta de fotos por cliente (vacía = desactivada).
    pub media_dir: String,
    /// Si es true, solo se incluyen clientes con foto.
    pub require_photo: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            template: DEFAULT_TEMPLATE.to_string(),
            variants: Vec::new(),
            cooldown_days: 30.0,
            max_per_day: 20,
            quiet_hours: QuietHours::default(),
            min_gap_seconds: 40.0,
            max_gap_seconds: 180.0,
            daily_window_start: HourValue::Text("09:00".to_string()),
            media_dir: String::new(),
            require_photo: false,
        }
    }
}

// --- Entrada ---

/// Cliente a reactivar (`{ name, contact, lastInboundAt, lastTopic, optedOut? }`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Client {
    pub name: Option<String>,
    pub contact: Option<String>,
    /// Cuándo escribió el cliente por última vez (obligatorio para escribirle).
    pub last_inbound_at: Option<Timestamp>,
    pub last_topic: Option<String>,
    pub opted_out: bool,
}

/// Entrada de `plan_campaign`.
#[derive(Default)]
pub struct PlanInput {
    pub clients: Vec<Client>,
    pub options: Options,
    pub state: Option<State>,
    pub now: Option<DateTime>,
    /// RNG inyectable (default: LCG con semilla del reloj) para pruebas reproducibles.
    pub random: Option<Box<dyn Fn() -> f64>>,
}

// --- Salida ---

/// Mensaje planificado (aún no enviado).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QueuedMessage {
    pub contact: String,
    pub name: String,
    pub text: String,
    pub photo: Option<String>,
    pub scheduled_at: String,
    /// Último mensaje del cliente (sin él, `wa_campaign_send` no le escribe).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub last_inbound_at: String,
}

/// Cliente rechazado con su motivo.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Rejected {
    pub contact: String,
    pub reason: String,
}

/// Resumen del plan.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total: usize,
    pub elegibles: usize,
    pub rechazados: usize,
    pub por_motivo: BTreeMap<String, usize>,
}

/// Resultado de `plan_campaign`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Plan {
    pub queue: Vec<QueuedMessage>,
    pub rejected: Vec<Rejected>,
    pub stats: Stats,
}

// --- Estado persistido ---

/// Registro de un contacto en el estado (solo `lastAt` es relevante).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ContactRecord {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_at: Option<Timestamp>,
}

/// Estado persistido en JSON (`{ lastCampaignAt, contacts, optOut }`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    pub last_campaign_at: Option<Timestamp>,
    pub contacts: BTreeMap<String, ContactRecord>,
    pub opt_out: Vec<String>,
}

fn timestamp_from_value(value: &serde_json::Value) -> Option<Timestamp> {
    match value {
        serde_json::Value::String(s) => Some(Timestamp::Text(s.clone())),
        serde_json::Value::Number(n) => n.as_f64().map(Timestamp::Number),
        _ => None,
    }
}

fn value_as_text(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

impl State {
    /// Normaliza JSON arbitrario como `normalizeState` del JS (nunca falla).
    pub fn from_json_value(value: &serde_json::Value) -> State {
        let Some(obj) = value.as_object() else {
            return State::default();
        };
        let last_campaign_at = obj
            .get("lastCampaignAt")
            .and_then(timestamp_from_value)
            .filter(|t| !matches!(t, Timestamp::Text(s) if s.is_empty()));
        let contacts = obj
            .get("contacts")
            .and_then(|v| v.as_object())
            .map(|map| {
                map.iter()
                    .filter_map(|(key, rec)| {
                        let rec = rec.as_object()?;
                        Some((
                            key.clone(),
                            ContactRecord {
                                last_at: rec.get("lastAt").and_then(timestamp_from_value),
                            },
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let opt_out = obj
            .get("optOut")
            .and_then(|v| v.as_array())
            .map(|list| list.iter().filter_map(value_as_text).collect())
            .unwrap_or_default();
        State {
            last_campaign_at,
            contacts,
            opt_out,
        }
    }
}

fn normalized_state(state: &State) -> State {
    let mut out = state.clone();
    if matches!(out.last_campaign_at.as_ref(), Some(Timestamp::Text(s)) if s.is_empty()) {
        out.last_campaign_at = None;
    }
    out
}

/// Lee el estado para enviar: sin archivo está vacío, pero si existe y no se entiende es un
/// error. Tratarlo como vacío olvidaría a quién se escribió ya.
pub fn load_state_checked(file: &Path) -> Result<State, String> {
    let name = "campaign-state.json";
    let text = match fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(State::default()),
        Err(e) => return Err(format!("{name} ilegible: {e}. No se envía nada.")),
    };
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(v) if v.is_object() => Ok(State::from_json_value(&v)),
        _ => Err(format!(
            "{name} está dañado y no se sabe a quién se escribió ya. Repáralo o bórralo conscientemente; no se envía nada."
        )),
    }
}

/// Lee el estado tolerando BOM y JSON inválido (devuelve estado vacío).
pub fn load_state(file: &Path) -> State {
    if file.as_os_str().is_empty() {
        return State::default();
    }
    let Ok(text) = fs::read_to_string(file) else {
        return State::default();
    };
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(value) => State::from_json_value(&value),
        Err(_) => State::default(),
    }
}

fn lexical_absolute(path: &Path) -> std::io::Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir => out.push(std::path::MAIN_SEPARATOR.to_string()),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(part) => out.push(part),
        }
    }
    Ok(out)
}

/// Guarda el estado en JSON (2 espacios + salto final) y devuelve la ruta resuelta.
///
/// Como el JS, solo crea el directorio si está dentro del directorio actual o del crate.
pub fn save_state(file: &Path, state: &State) -> Result<PathBuf, String> {
    if file.as_os_str().is_empty() {
        return Err("saveState: falta la ruta del archivo de estado.".to_string());
    }
    let resolved = lexical_absolute(file).map_err(|e| format!("saveState: {}", e))?;
    if let Some(dir) = resolved.parent() {
        if !dir.as_os_str().is_empty() && !dir.exists() {
            let cwd = std::env::current_dir().ok();
            let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
            let inside = cwd
                .as_deref()
                .map(|root| resolved.starts_with(root))
                .unwrap_or(false)
                || resolved.starts_with(manifest);
            if !inside {
                return Err(format!(
                    "saveState: el directorio {} no existe y está fuera del repo; créalo a mano.",
                    dir.display()
                ));
            }
            fs::create_dir_all(dir)
                .map_err(|e| format!("saveState: no se pudo crear {}: {}", dir.display(), e))?;
        }
    }
    let normalized = normalized_state(state);
    let mut json = serde_json::to_string_pretty(&normalized)
        .map_err(|e| format!("saveState: JSON inválido: {}", e))?;
    json.push('\n');
    fs::write(&resolved, json).map_err(|e| {
        format!(
            "saveState: no se pudo escribir {}: {}",
            resolved.display(),
            e
        )
    })?;
    Ok(resolved)
}

// --- Envío de una campaña ya planificada (#46) ---

/// Tope de mensajes por llamada a `wa_campaign_send` (lote pequeño y humano).
pub const MAX_BATCH: usize = 10;

/// Lee y valida la cola de envío: el array `queue` de `wa_campaign_plan`
/// (también acepta el plan completo `{queue:[...]}`).
///
/// — Ensures: si devuelve `Ok`, todo mensaje trae `contact` normalizado no vacío
/// y `text` no vacío tras trim; en caso contrario devuelve `Err` con el índice.
pub fn parse_send_queue(value: &serde_json::Value) -> Result<Vec<QueuedMessage>, String> {
    let arr = value
        .get("queue")
        .and_then(serde_json::Value::as_array)
        .or_else(|| value.as_array())
        .ok_or_else(|| {
            "Falta el parámetro \"queue\": array de la cola devuelta por wa_campaign_plan."
                .to_string()
        })?;
    let mut out = Vec::new();
    for (i, item) in arr.iter().enumerate() {
        let mut msg: QueuedMessage = serde_json::from_value(item.clone())
            .map_err(|e| format!("Mensaje {} inválido: {e}", i + 1))?;
        msg.contact = normalize_to(&msg.contact);
        if msg.contact.is_empty() {
            return Err(format!("Mensaje {}: falta contact.", i + 1));
        }
        if msg.text.trim().is_empty() {
            return Err(format!("Mensaje {}: falta text.", i + 1));
        }
        out.push(msg);
    }
    debug_assert!(out
        .iter()
        .all(|m| !m.contact.is_empty() && !m.text.trim().is_empty()));
    Ok(out)
}

/// Espera en ms hasta `scheduledAt` (0 si ya pasó o la fecha no es válida).
pub fn wait_ms(scheduled_at: &str, now: DateTime) -> i64 {
    DateTime::parse(scheduled_at)
        .map(|t| (t.ms - now.ms).max(0))
        .unwrap_or(0)
}

/// Cuántos mensajes de campaña ya salieron hoy según el estado.
///
/// — Ensures: `0 <= resultado <= state.contacts.len()`.
pub fn sent_today(state: &State, now: DateTime) -> i64 {
    let today = now.local_day_key();
    let n = state
        .contacts
        .values()
        .filter(|r| {
            r.last_at
                .as_ref()
                .and_then(Timestamp::to_datetime)
                .map(|d| d.local_day_key() == today)
                .unwrap_or(false)
        })
        .count() as i64;
    debug_assert!(n >= 0 && (n as usize) <= state.contacts.len());
    n
}

/// Cupo restante hoy para `max_per_day` (nunca negativo).
///
/// — Ensures: `0 <= resultado <= max(max_per_day, 0)`.
pub fn remaining_today(state: &State, now: DateTime, max_per_day: i64) -> i64 {
    let out = (max_per_day.max(0) - sent_today(state, now)).max(0);
    debug_assert!(out >= 0 && out <= max_per_day.max(0));
    out
}

/// ¿El contacto está en cooldown de campaña (`cooldown_days` desde el último envío)?
///
/// — Requires: nada sobre `cooldown_days` (no finito o negativo = default 30 / 0).
/// — Ensures: sin registro previo con fecha válida devuelve `false`; nunca entra
/// en pánico con valores extremos.
pub fn contact_in_cooldown(
    state: &State,
    contact: &str,
    now: DateTime,
    cooldown_days: f64,
) -> bool {
    let days = if cooldown_days.is_finite() {
        cooldown_days.max(0.0)
    } else {
        30.0
    };
    debug_assert!(days.is_finite() && days >= 0.0);
    let Some(last) = find_state_contact(state, contact)
        .and_then(|r| r.last_at.as_ref())
        .and_then(Timestamp::to_datetime)
    else {
        return false;
    };
    ((now.ms - last.ms) as f64) < days * DAY_MS as f64
}

/// ¿El contacto está en la lista de opt-out del estado de campaña?
pub fn state_is_opt_out(state: &State, contact: &str) -> bool {
    state.opt_out.iter().any(|c| same_contact(c, contact))
}

/// Registra un envío en el estado de campaña (actualiza el contacto y lastCampaignAt).
///
/// — Requires: `normalize_to(contact)` no vacío (quien llama ya lo validó).
/// — Ensures: el contacto queda localizable en `state.contacts` con `last_at` =
/// `at`, y `last_campaign_at == at` (misma marca ISO).
pub fn record_send(state: &mut State, contact: &str, at: DateTime) {
    debug_assert!(
        !normalize_to(contact).is_empty(),
        "record_send con contacto vacío"
    );
    let iso = at.to_iso_utc();
    let key = state
        .contacts
        .keys()
        .find(|k| same_contact(k, contact))
        .cloned()
        .unwrap_or_else(|| normalize_to(contact));
    state.contacts.insert(
        key,
        ContactRecord {
            last_at: Some(Timestamp::Text(iso.clone())),
        },
    );
    state.last_campaign_at = Some(Timestamp::Text(iso.clone()));
    debug_assert_eq!(state.last_campaign_at, Some(Timestamp::Text(iso)));
    debug_assert!(
        find_state_contact(state, contact).is_some(),
        "record_send no dejó localizable al contacto"
    );
}

/// Tamaño efectivo del lote: lo pedido acotado a [1, MAX_BATCH] y al total.
///
/// — Ensures: `resultado <= MAX_BATCH` y `resultado <= total`
/// (0 solo si `total == 0`).
pub fn batch_limit(requested: Option<i64>, total: usize) -> usize {
    let n = clamp_int(requested, 1, MAX_BATCH as i64, MAX_BATCH as i64) as usize;
    let out = n.min(total);
    debug_assert!(out <= MAX_BATCH && out <= total);
    out
}

// --- Utilidades del planificador ---

fn same_contact(a: &str, b: &str) -> bool {
    let ka = normalize_to(a).to_lowercase();
    let kb = normalize_to(b).to_lowercase();
    if ka.is_empty() || kb.is_empty() {
        return false;
    }
    if ka == kb {
        return true;
    }
    let da: String = ka.chars().filter(|c| c.is_ascii_digit()).collect();
    let db: String = kb.chars().filter(|c| c.is_ascii_digit()).collect();
    da.len() >= 6 && db.len() >= 6 && da == db
}

fn find_state_contact<'a>(state: &'a State, contact: &str) -> Option<&'a ContactRecord> {
    state
        .contacts
        .iter()
        .find(|(key, _)| same_contact(key, contact))
        .map(|(_, record)| record)
}

struct QuietWindow {
    enabled: bool,
    start: i32,
    end: i32,
}

fn is_quiet(date: DateTime, quiet: &QuietWindow) -> bool {
    if !quiet.enabled {
        return false;
    }
    let m = date.minutes_of_day();
    if quiet.start <= quiet.end {
        m >= quiet.start && m < quiet.end
    } else {
        m >= quiet.start || m < quiet.end
    }
}

fn is_allowed(date: DateTime, window_start: i32, quiet: &QuietWindow) -> bool {
    date.minutes_of_day() >= window_start && !is_quiet(date, quiet)
}

/// Primer instante permitido >= date (minuto a minuto; como máximo 3 días).
///
/// — Requires: `0 <= window_start < 1440` y `quiet.start/end` en minutos del día
/// (los garantiza `to_minutes` en el llamante).
/// — Ensures: el resultado no es anterior a `date`.
fn next_allowed(date: DateTime, window_start: i32, quiet: &QuietWindow) -> DateTime {
    debug_assert!((0..24 * 60).contains(&window_start));
    debug_assert!((0..24 * 60).contains(&quiet.start) && (0..24 * 60).contains(&quiet.end));
    if is_allowed(date, window_start, quiet) {
        return date;
    }
    let mut minute = date.ms.div_euclid(60_000) + 1;
    let limit = 3 * 24 * 60;
    let mut current = DateTime::from_millis(minute * 60_000);
    let mut i = 0;
    while i < limit && !is_allowed(current, window_start, quiet) {
        minute += 1;
        current = DateTime::from_millis(minute * 60_000);
        i += 1;
    }
    debug_assert!(
        current.ms >= date.ms,
        "next_allowed retrocedió en el tiempo"
    );
    current
}

/// Elige plantilla: variante al azar si hay; si no, la plantilla base.
fn pick_template(options: &Options, rng: &mut Random<'_>) -> String {
    let variants: Vec<&String> = options
        .variants
        .iter()
        .filter(|v| !v.trim().is_empty())
        .collect();
    if variants.is_empty() {
        return if options.template.is_empty() {
            DEFAULT_TEMPLATE.to_string()
        } else {
            options.template.clone()
        };
    }
    let idx = ((rng.next() * variants.len() as f64) as usize) % variants.len();
    variants[idx].clone()
}

fn collapse_spaces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_space = false;
    for c in text.chars() {
        if c == ' ' || c == '\t' {
            if !prev_space {
                out.push(' ');
            }
            prev_space = true;
        } else {
            out.push(c);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

fn fill_template(template: &str, nombre: &str, tema: &str, dias: i64) -> String {
    let filled = template
        .replace("{nombre}", nombre)
        .replace("{tema}", tema)
        .replace("{dias}", &dias.to_string());
    collapse_spaces(&filled)
}

/// RNG del planificador: el inyectado o el LCG reproducible de `humanizer`.
enum Random<'a> {
    Custom(&'a dyn Fn() -> f64),
    Lcg(Lcg),
}

impl Random<'_> {
    /// — Ensures: valor en `[0, 0.999999]` siempre (fuente no finita → 0.5).
    fn next(&mut self) -> f64 {
        let raw = match self {
            Random::Custom(f) => f(),
            Random::Lcg(lcg) => lcg.next_f64(),
        };
        let out = if raw.is_finite() {
            raw.clamp(0.0, 0.999_999)
        } else {
            0.5
        };
        debug_assert!((0.0..=0.999_999).contains(&out));
        out
    }
}

// --- Planificador ---

/// Planifica una campaña de reactivación (no envía nada).
///
/// Reglas: solo clientes con historial entrante, opt-out, cooldown por contacto,
/// límite diario (incluye envíos de hoy del estado), ventana horaria y horas de
/// silencio, copy personalizado y pausas crecientes entre envíos.
///
/// — Ensures: cada cliente de entrada aparece exactamente una vez (en `queue` o
/// en `rejected`); `queue.len() <= remaining_today` (cupo diario neto);
/// ningún contacto se repite en la cola; todo mensaje encolado trae contacto y
/// texto no vacíos.
pub fn plan_campaign(input: &PlanInput) -> Plan {
    let options = &input.options;
    let now = input.now.unwrap_or_else(DateTime::now);
    let state = input.state.clone().unwrap_or_default();

    let quiet = QuietWindow {
        enabled: options.quiet_hours.enabled,
        start: to_minutes(&options.quiet_hours.start, 20 * 60),
        end: to_minutes(&options.quiet_hours.end, 8 * 60),
    };
    let cooldown_days = if options.cooldown_days.is_finite() {
        options.cooldown_days.max(0.0)
    } else {
        30.0
    };
    let max_per_day = clamp_int(Some(options.max_per_day), 0, 10_000, 20);
    let min_gap = if options.min_gap_seconds.is_finite() {
        options.min_gap_seconds.max(0.0)
    } else {
        40.0
    };
    let max_gap_raw = if options.max_gap_seconds.is_finite() {
        options.max_gap_seconds
    } else {
        180.0
    };
    let max_gap = max_gap_raw.max(min_gap);
    let window_start = to_minutes(&options.daily_window_start, 9 * 60);
    let media_dir = options.media_dir.as_str();
    let require_photo = options.require_photo;

    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(7)
        ^ (now.ms as u64).rotate_left(17);
    let mut rng = match &input.random {
        Some(f) => Random::Custom(f.as_ref()),
        None => Random::Lcg(Lcg::new(seed)),
    };

    // Cuántos mensajes de campaña ya salieron hoy (según el estado).
    let today = now.local_day_key();
    let mut sent_today: i64 = 0;
    for record in state.contacts.values() {
        if let Some(sent) = record.last_at.as_ref().and_then(Timestamp::to_datetime) {
            if sent.local_day_key() == today {
                sent_today += 1;
            }
        }
    }
    let remaining_today = (max_per_day - sent_today).max(0);

    let mut queue: Vec<QueuedMessage> = Vec::new();
    let mut rejected: Vec<Rejected> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut cursor = now;

    for client in &input.clients {
        let contact = client
            .contact
            .as_deref()
            .map(normalize_to)
            .unwrap_or_default();
        let trimmed_name = client.name.as_deref().unwrap_or("").trim();
        let name = if trimmed_name.is_empty() {
            contact.clone()
        } else {
            trimmed_name.to_string()
        };
        let mut reject = |reason: &str| {
            rejected.push(Rejected {
                contact: contact.clone(),
                reason: reason.to_string(),
            });
        };

        if contact.is_empty() {
            reject("sin contacto");
            continue;
        }
        if seen.iter().any(|c| same_contact(c, &contact)) {
            reject("duplicado en la campaña");
            continue;
        }
        seen.push(contact.clone());

        let inbound = client
            .last_inbound_at
            .as_ref()
            .and_then(Timestamp::to_datetime);
        let Some(inbound) = inbound else {
            reject("sin historial entrante (sería spam)");
            continue;
        };

        let opted_out = client.opted_out || state.opt_out.iter().any(|c| same_contact(c, &contact));
        if opted_out {
            reject("opt-out");
            continue;
        }

        let record = find_state_contact(&state, &contact);
        let last_sent = record
            .and_then(|r| r.last_at.as_ref())
            .and_then(Timestamp::to_datetime);
        if let Some(last) = last_sent {
            if ((now.ms - last.ms) as f64) < cooldown_days * DAY_MS as f64 {
                reject("cooldown");
                continue;
            }
        }

        if queue.len() as i64 >= remaining_today {
            reject("límite diario");
            continue;
        }

        let template = pick_template(options, &mut rng);
        let dias = (((now.ms - inbound.ms) as f64) / DAY_MS as f64)
            .floor()
            .max(0.0) as i64;
        let tema = client
            .last_topic
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or("tu última consulta")
            .to_string();
        let text = fill_template(&template, &name, &tema, dias);

        cursor = next_allowed(cursor, window_start, &quiet);

        let mut photo: Option<String> = None;
        if !media_dir.is_empty() {
            match resolve_media(Path::new(media_dir), &contact, &name) {
                Ok(found) => photo = Some(found.to_string_lossy().into_owned()),
                Err(_) if require_photo => {
                    reject("sin foto");
                    continue;
                }
                Err(_) => {}
            }
        }

        queue.push(QueuedMessage {
            contact: contact.clone(),
            name: name.clone(),
            text,
            photo,
            scheduled_at: cursor.to_iso_utc(),
            last_inbound_at: inbound.to_iso_utc(),
        });

        let gap = min_gap + rng.next() * (max_gap - min_gap);
        cursor = cursor.add_ms((gap * 1000.0).round() as i64);
    }

    let mut por_motivo: BTreeMap<String, usize> = BTreeMap::new();
    for r in &rejected {
        *por_motivo.entry(r.reason.clone()).or_insert(0) += 1;
    }

    debug_assert!(
        (queue.len() as i64) <= remaining_today,
        "plan_campaign excedió el cupo diario"
    );
    debug_assert!(queue
        .iter()
        .all(|m| !m.contact.is_empty() && !m.text.trim().is_empty()));
    debug_assert!(
        queue.iter().enumerate().all(|(i, m)| queue[..i]
            .iter()
            .all(|prev| !same_contact(&prev.contact, &m.contact))),
        "plan_campaign encoló un contacto duplicado"
    );

    let stats = Stats {
        total: input.clients.len(),
        elegibles: queue.len(),
        rechazados: rejected.len(),
        por_motivo,
    };
    debug_assert_eq!(stats.elegibles + stats.rechazados, stats.total);
    Plan {
        queue,
        rejected,
        stats,
    }
}

#[cfg(test)]
#[allow(clippy::needless_update)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn now_dt() -> DateTime {
        // 15 ene 2026, 09:00 hora local (como el JS).
        DateTime::from_local(2026, 1, 15, 9, 0, 0)
    }

    fn iso_days_ago(days: i64) -> String {
        DateTime::from_millis(now_dt().ms - days * DAY_MS).to_iso_utc()
    }

    fn base_options() -> Options {
        Options {
            template: "Hola {nombre}, te escribo por {tema}. Han pasado {dias} días.".to_string(),
            cooldown_days: 30.0,
            max_per_day: 20,
            quiet_hours: QuietHours {
                enabled: true,
                start: HourValue::Number(20.0),
                end: HourValue::Number(8.0),
            },
            min_gap_seconds: 40.0,
            max_gap_seconds: 180.0,
            daily_window_start: HourValue::Text("09:00".to_string()),
            ..Options::default()
        }
    }

    fn client(name: &str, contact: &str) -> Client {
        Client {
            name: Some(name.to_string()),
            contact: Some(contact.to_string()),
            last_inbound_at: Some(Timestamp::Text(iso_days_ago(10))),
            last_topic: Some("el pedido".to_string()),
            opted_out: false,
        }
    }

    fn fixed_random(value: f64) -> Option<Box<dyn Fn() -> f64>> {
        Some(Box::new(move || value))
    }

    fn seq_random(values: &'static [f64]) -> Option<Box<dyn Fn() -> f64>> {
        let i = Cell::new(0usize);
        Some(Box::new(move || {
            let v = values[i.get() % values.len()];
            i.set(i.get() + 1);
            v
        }))
    }

    fn contact_record(days_ago: i64) -> ContactRecord {
        ContactRecord {
            last_at: Some(Timestamp::Text(iso_days_ago(days_ago))),
        }
    }

    #[test]
    fn rechaza_numeros_nuevos_sin_historial_entrante() {
        let plan = plan_campaign(&PlanInput {
            clients: vec![Client {
                last_inbound_at: None,
                ..client("Ana", "+57 300 111 2200")
            }],
            options: base_options(),
            now: Some(now_dt()),
            random: fixed_random(0.5),
            ..PlanInput::default()
        });
        assert_eq!(plan.queue.len(), 0);
        assert_eq!(plan.rejected.len(), 1);
        assert!(plan.rejected[0].reason.contains("sin historial entrante"));
        assert_eq!(plan.stats.total, 1);
        assert_eq!(plan.stats.elegibles, 0);
        assert_eq!(plan.stats.rechazados, 1);
    }

    #[test]
    fn rechaza_opt_out_del_cliente_y_del_estado() {
        let plan = plan_campaign(&PlanInput {
            clients: vec![
                Client {
                    opted_out: true,
                    ..client("Opt", "+57 300 000 1001")
                },
                client("State", "+57 300 000 1002"),
            ],
            options: base_options(),
            state: Some(State {
                opt_out: vec!["+57 300 000 1002".to_string()],
                ..State::default()
            }),
            now: Some(now_dt()),
            random: fixed_random(0.5),
            ..PlanInput::default()
        });
        assert_eq!(plan.queue.len(), 0);
        assert_eq!(plan.rejected.len(), 2);
        for r in &plan.rejected {
            assert!(r.reason.contains("opt-out"));
        }
    }

    #[test]
    fn cooldown_por_contacto() {
        let contact = "+57 300 000 2001";
        let state_with = |days: i64| State {
            contacts: BTreeMap::from([(contact.to_string(), contact_record(days))]),
            ..State::default()
        };

        let recent = plan_campaign(&PlanInput {
            clients: vec![client("Ana", contact)],
            options: base_options(),
            state: Some(state_with(5)),
            now: Some(now_dt()),
            random: fixed_random(0.5),
            ..PlanInput::default()
        });
        assert_eq!(recent.queue.len(), 0);
        assert!(recent.rejected[0].reason.contains("cooldown"));

        let old = plan_campaign(&PlanInput {
            clients: vec![client("Ana", contact)],
            options: base_options(),
            state: Some(state_with(40)),
            now: Some(now_dt()),
            random: fixed_random(0.5),
            ..PlanInput::default()
        });
        assert_eq!(old.queue.len(), 1);
        assert_eq!(old.rejected.len(), 0);
    }

    #[test]
    fn limite_diario_recorta_y_cuenta_enviados_hoy() {
        let plan = plan_campaign(&PlanInput {
            clients: vec![
                client("A", "+57 300 000 3001"),
                client("B", "+57 300 000 3002"),
                client("C", "+57 300 000 3003"),
            ],
            options: Options {
                max_per_day: 2,
                ..base_options()
            },
            now: Some(now_dt()),
            random: fixed_random(0.5),
            ..PlanInput::default()
        });
        assert_eq!(plan.queue.len(), 2);
        assert_eq!(plan.rejected.len(), 1);
        assert!(plan.rejected[0].reason.contains("límite diario"));

        // Si el estado ya registra un envío hoy, no queda cupo diario.
        let full = plan_campaign(&PlanInput {
            clients: vec![client("D", "+57 300 000 3004")],
            options: Options {
                max_per_day: 1,
                ..base_options()
            },
            state: Some(State {
                contacts: BTreeMap::from([(
                    "+57 300 000 3999".to_string(),
                    ContactRecord {
                        last_at: Some(Timestamp::Text(
                            DateTime::from_millis(now_dt().ms - 3_600_000).to_iso_utc(),
                        )),
                    },
                )]),
                ..State::default()
            }),
            now: Some(now_dt()),
            random: fixed_random(0.5),
            ..PlanInput::default()
        });
        assert_eq!(full.queue.len(), 0);
        assert!(full.rejected[0].reason.contains("límite diario"));
    }

    #[test]
    fn personaliza_nombre_tema_y_dias() {
        let plan = plan_campaign(&PlanInput {
            clients: vec![Client {
                last_inbound_at: Some(Timestamp::Text(iso_days_ago(3))),
                ..client("Ana", "+57 300 000 4001")
            }],
            options: base_options(),
            now: Some(now_dt()),
            random: fixed_random(0.5),
            ..PlanInput::default()
        });
        assert_eq!(
            plan.queue[0].text,
            "Hola Ana, te escribo por el pedido. Han pasado 3 días."
        );
        assert_eq!(plan.queue[0].name, "Ana");

        // Sin lastTopic usa el fallback.
        let sin_tema = plan_campaign(&PlanInput {
            clients: vec![Client {
                last_topic: Some(String::new()),
                last_inbound_at: Some(Timestamp::Text(iso_days_ago(1))),
                ..client("Beto", "+57 300 000 4002")
            }],
            options: base_options(),
            now: Some(now_dt()),
            random: fixed_random(0.5),
            ..PlanInput::default()
        });
        assert!(sin_tema.queue[0].text.contains("por tu última consulta"));
    }

    #[test]
    fn respeta_ventana_y_horas_de_silencio() {
        let early = DateTime::from_local(2026, 1, 15, 6, 30, 0); // antes de la ventana
        let plan = plan_campaign(&PlanInput {
            clients: vec![
                client("A", "+57 300 000 5001"),
                client("B", "+57 300 000 5002"),
                client("C", "+57 300 000 5003"),
            ],
            options: base_options(),
            now: Some(early),
            random: fixed_random(0.5),
            ..PlanInput::default()
        });
        assert_eq!(plan.queue.len(), 3);
        for m in &plan.queue {
            let parts = DateTime::parse(&m.scheduled_at).unwrap().local_parts();
            let h = parts.hour as f64 + parts.minute as f64 / 60.0;
            assert!(
                (9.0..20.0).contains(&h),
                "fuera de la ventana 09:00-20:00: {}",
                m.scheduled_at
            );
            assert_eq!(parts.day, 15);
        }

        // De noche arranca al día siguiente a las 09:00.
        let night = DateTime::from_local(2026, 1, 15, 22, 0, 0);
        let plan_night = plan_campaign(&PlanInput {
            clients: vec![client("D", "+57 300 000 5004")],
            options: base_options(),
            now: Some(night),
            random: fixed_random(0.5),
            ..PlanInput::default()
        });
        let parts = DateTime::parse(&plan_night.queue[0].scheduled_at)
            .unwrap()
            .local_parts();
        assert_eq!(parts.day, 16);
        assert_eq!(parts.hour, 9);
        assert_eq!(parts.minute, 0);
    }

    #[test]
    fn cola_ordenada_y_espaciada_con_rng_fijo() {
        let clients: Vec<Client> = (0..5)
            .map(|i| client(&format!("C{}", i), &format!("+57 300 000 60{}0", i)))
            .collect();
        let plan = plan_campaign(&PlanInput {
            clients: clients.clone(),
            options: base_options(),
            now: Some(now_dt()),
            random: fixed_random(0.5),
            ..PlanInput::default()
        });
        assert_eq!(plan.queue.len(), 5);

        let times: Vec<i64> = plan
            .queue
            .iter()
            .map(|m| DateTime::parse(&m.scheduled_at).unwrap().ms)
            .collect();
        for i in 1..times.len() {
            let gap = (times[i] - times[i - 1]) as f64 / 1000.0;
            assert!(times[i] > times[i - 1], "scheduledAt debe ser creciente");
            assert!(
                (40.0..=180.0).contains(&gap),
                "gap {}s fuera de [40,180]",
                gap
            );
        }
        // random 0.5 => 40 + 0.5 * (180 - 40) = 110 s exactos.
        assert_eq!((times[1] - times[0]) as f64 / 1000.0, 110.0);

        // El random extremo también queda acotado.
        let plan2 = plan_campaign(&PlanInput {
            clients: clients[..4].to_vec(),
            options: base_options(),
            now: Some(now_dt()),
            random: seq_random(&[0.0, 0.999, 0.25]),
            ..PlanInput::default()
        });
        let t2: Vec<i64> = plan2
            .queue
            .iter()
            .map(|m| DateTime::parse(&m.scheduled_at).unwrap().ms)
            .collect();
        for j in 1..t2.len() {
            let gap = (t2[j] - t2[j - 1]) as f64 / 1000.0;
            assert!(
                (40.0..=180.0).contains(&gap),
                "gap {}s fuera de [40,180]",
                gap
            );
        }
    }

    #[test]
    fn un_mismo_cliente_nunca_recibe_dos_mensajes() {
        let plan = plan_campaign(&PlanInput {
            clients: vec![
                client("Ana", "+57 300 111 2233"),
                client("Ana bis", "+573001112233"),
            ],
            options: base_options(),
            now: Some(now_dt()),
            random: fixed_random(0.5),
            ..PlanInput::default()
        });
        assert_eq!(plan.queue.len(), 1);
        assert_eq!(plan.rejected.len(), 1);
        assert!(plan.rejected[0].reason.contains("duplicado"));
    }

    #[test]
    fn variants_elige_plantilla_por_cliente() {
        let plan = plan_campaign(&PlanInput {
            clients: vec![
                client("Ana", "+57 300 000 7001"),
                client("Beto", "+57 300 000 7002"),
            ],
            options: Options {
                variants: vec!["A: {nombre}".to_string(), "B: {nombre}".to_string()],
                ..base_options()
            },
            now: Some(now_dt()),
            random: seq_random(&[0.1, 0.5, 0.9, 0.5]),
            ..PlanInput::default()
        });
        assert_eq!(plan.queue[0].text, "A: Ana");
        assert_eq!(plan.queue[1].text, "B: Beto");
    }

    #[test]
    fn load_save_state_ida_y_vuelta() {
        let dir = std::env::temp_dir().join(format!("campaign-rust-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("state.json");
        assert_eq!(load_state(&file), State::default());

        let state = State {
            last_campaign_at: Some(Timestamp::Text("2026-01-15T14:00:00.000Z".to_string())),
            contacts: BTreeMap::from([(
                "+57 300 111 2233".to_string(),
                ContactRecord {
                    last_at: Some(Timestamp::Text("2026-01-15T14:00:00.000Z".to_string())),
                },
            )]),
            opt_out: vec!["+57 300 999 8888".to_string()],
        };
        let saved = save_state(&file, &state).unwrap();
        assert_eq!(saved, file);

        let back = load_state(&file);
        assert_eq!(
            back.last_campaign_at,
            Some(Timestamp::Text("2026-01-15T14:00:00.000Z".to_string()))
        );
        assert_eq!(
            back.contacts["+57 300 111 2233"].last_at,
            Some(Timestamp::Text("2026-01-15T14:00:00.000Z".to_string()))
        );
        assert_eq!(back.opt_out, vec!["+57 300 999 8888".to_string()]);

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn fechas_iso_ida_y_vuelta() {
        let dt = DateTime::parse("2026-01-15T09:00:00.000Z").unwrap();
        assert_eq!(dt.to_iso_utc(), "2026-01-15T09:00:00.000Z");

        let local = DateTime::from_local(2026, 1, 15, 9, 0, 0);
        let parts = local.local_parts();
        assert_eq!(
            (parts.year, parts.month, parts.day, parts.hour, parts.minute),
            (2026, 1, 15, 9, 0)
        );
        assert_eq!(DateTime::parse("2026-01-15T09:00:00").unwrap(), local);
        // Solo fecha: medianoche UTC (peculiaridad de Date.parse).
        assert_eq!(
            DateTime::parse("2026-01-15").unwrap().ms,
            days_from_civil(2026, 1, 15) * DAY_MS
        );
        assert!(DateTime::parse("no es fecha").is_none());
        assert!(DateTime::parse("2026-13-01").is_none());
    }

    #[test]
    fn foto_por_cliente_con_media_dir() {
        let dir = std::env::temp_dir().join(format!("campaign-media-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("573001112233.jpg"), b"x").unwrap();
        fs::write(dir.join("Beto.png"), b"x").unwrap();

        let plan = plan_campaign(&PlanInput {
            clients: vec![
                client("Ana", "+57 300 111 2233"),
                client("Beto", "+57 300 222 3333"),
                client("Sin Foto", "+57 300 444 5555"),
            ],
            options: Options {
                media_dir: dir.to_string_lossy().into_owned(),
                require_photo: true,
                ..base_options()
            },
            now: Some(now_dt()),
            random: fixed_random(0.5),
            ..PlanInput::default()
        });
        assert_eq!(plan.queue.len(), 2);
        assert!(plan.queue[0]
            .photo
            .as_deref()
            .unwrap()
            .ends_with("573001112233.jpg"));
        assert!(plan.queue[1]
            .photo
            .as_deref()
            .unwrap()
            .ends_with("Beto.png"));
        assert_eq!(plan.rejected.len(), 1);
        assert_eq!(plan.rejected[0].reason, "sin foto");

        fs::remove_dir_all(&dir).unwrap();
    }

    fn queue_item(contact: &str, text: &str, scheduled: &str) -> serde_json::Value {
        serde_json::json!({
            "contact": contact, "name": "Ana", "text": text, "scheduledAt": scheduled
        })
    }

    #[test]
    fn parse_send_queue_acepta_array_o_plan_y_valida_campos() {
        let arr = serde_json::json!([queue_item(
            "+57 300 111 2233",
            "hola",
            "2026-01-15T09:00:00.000Z"
        )]);
        let items = parse_send_queue(&arr).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].contact, "+573001112233");
        assert_eq!(items[0].text, "hola");

        let plan = serde_json::json!({ "queue": [queue_item("3001112233", "hey", "")] });
        assert_eq!(parse_send_queue(&plan).unwrap()[0].text, "hey");

        assert!(parse_send_queue(&serde_json::json!({})).is_err());
        assert!(parse_send_queue(&serde_json::json!([{ "text": "x" }])).is_err());
        assert!(parse_send_queue(&serde_json::json!([{ "contact": "300" }])).is_err());
        assert!(parse_send_queue(&serde_json::json!([])).unwrap().is_empty());
    }

    #[test]
    fn contratos_de_cupo_y_lote() {
        // remaining_today nunca sale de [0, max(0, max_per_day)], ni con cupo negativo.
        let now = now_dt();
        let st = State::default();
        assert_eq!(remaining_today(&st, now, -5), 0);
        assert_eq!(remaining_today(&st, now, 0), 0);
        // batch_limit está acotado a MAX_BATCH y al total disponible.
        assert_eq!(batch_limit(None, 0), 0);
        assert_eq!(batch_limit(Some(999), 3), 3);
        assert_eq!(batch_limit(Some(0), 50), 1);
        assert_eq!(batch_limit(Some(7), 50), 7);
        // record_send deja el contacto localizable con la marca dada.
        let mut st = State::default();
        record_send(&mut st, "+57 300 111 2233", now);
        assert!(find_state_contact(&st, "573001112233").is_some());
        assert_eq!(st.last_campaign_at, Some(Timestamp::Text(now.to_iso_utc())));
    }

    #[test]
    fn wait_ms_respeta_scheduled_at() {
        let now = DateTime::parse("2026-01-15T09:00:00.000Z").unwrap();
        assert_eq!(wait_ms("2026-01-15T09:00:30.000Z", now), 30_000);
        assert_eq!(wait_ms("2026-01-15T08:59:00.000Z", now), 0);
        assert_eq!(wait_ms("no es fecha", now), 0);
        assert_eq!(wait_ms("", now), 0);
    }

    #[test]
    fn estado_de_campana_cuenta_hoy_cooldown_y_registra() {
        let now = DateTime::parse("2026-01-15T09:00:00.000Z").unwrap();
        let contact = "+57 300 111 2233";
        let mut st = State::default();
        assert_eq!(remaining_today(&st, now, 3), 3);
        record_send(&mut st, contact, now);
        assert_eq!(sent_today(&st, now), 1);
        assert_eq!(remaining_today(&st, now, 3), 2);
        assert!(contact_in_cooldown(&st, contact, now, 30.0));
        assert!(!contact_in_cooldown(&st, contact, now, 0.0));
        // Un segundo envío al mismo contacto actualiza el registro, no lo duplica.
        record_send(&mut st, contact, now.add_ms(1000));
        assert_eq!(st.contacts.len(), 1);
        // Pasado el cooldown ya no bloquea y deja de contar para hoy.
        let later = now.add_ms(31 * DAY_MS);
        assert!(!contact_in_cooldown(&st, contact, later, 30.0));
        assert_eq!(sent_today(&st, later), 0);
        st.opt_out.push(contact.to_string());
        assert!(state_is_opt_out(&st, contact));
        assert!(!state_is_opt_out(&st, "+57 300 111 9999"));
    }

    #[test]
    fn batch_limit_acota_entre_uno_y_diez() {
        assert_eq!(batch_limit(None, 50), MAX_BATCH);
        assert_eq!(batch_limit(Some(3), 50), 3);
        assert_eq!(batch_limit(Some(0), 50), 1);
        assert_eq!(batch_limit(Some(99), 50), MAX_BATCH);
        assert_eq!(batch_limit(Some(5), 2), 2);
    }

    use proptest::prelude::*;

    proptest! {
        // #79: cualquier string es aceptado sin desmayar.
        #[test]
        fn prop_date_time_parse_no_panica(s in any::<String>()) {
            let _ = DateTime::parse(&s);
        }

        // #79: si parsea, su ISO propio vuelve a parsear al mismo instante.
        #[test]
        fn prop_date_time_parse_iso_ida_y_vuelta(s in ".*") {
            if let Some(dt) = DateTime::parse(&s) {
                let iso = dt.to_iso_utc();
                let back = DateTime::parse(&iso).expect("el ISO generado debe re-parsear");
                prop_assert_eq!(back.ms, dt.ms, "iso: {}", iso);
            }
        }
    }
}
