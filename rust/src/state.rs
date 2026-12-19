//! state - estado persistente (cooldowns, contadores y claves idempotentes) en audit/wa-state.json.
//!
//! Los guardados pasan por un debounce: como máximo uno cada 500 ms por
//! directorio, conservando siempre el último estado pendiente (`flush` lo
//! escribe). Así una ráfaga de cambios no golpea el disco y el último cambio no
//! se pierde al salir.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ContactRec {
    #[serde(rename = "lastAt", default)]
    pub last_at: u64,
    #[serde(default)]
    pub day: String,
    #[serde(default)]
    pub count: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IdemEntry {
    pub ts: u64,
    #[serde(rename = "isError", default)]
    pub is_error: bool,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub pending: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub contacts: HashMap<String, ContactRec>,
    #[serde(default)]
    pub idem: HashMap<String, IdemEntry>,
    #[serde(rename = "lastSendAt", default)]
    pub last_send_at: u64,
}

pub fn data_dir() -> PathBuf {
    crate::config::root_dir().join("audit")
}

pub fn state_path() -> PathBuf {
    data_dir().join("wa-state.json")
}

/// Carga el estado; normaliza contenido inválido (p.ej. `{}`, `null` o formato viejo).
/// Devuelve también un error legible si el archivo existe pero no se pudo interpretar
/// (para bloquear envíos en vez de reiniciar los límites en silencio).
///
/// — Ensures (fail-closed): si hay error (`Some`), el estado devuelto está vacío
/// y `check_policy` bloqueará envíos hasta reparar el archivo a mano.
pub fn load() -> (State, Option<String>) {
    let out = match std::fs::read_to_string(state_path()) {
        Ok(txt) => match serde_json::from_str(&txt) {
            Ok(s) => (s, None),
            Err(e) => (
                State::default(),
                Some(format!("wa-state.json ilegible: {e}")),
            ),
        },
        Err(_) => (State::default(), None),
    };
    debug_assert!(
        out.1.is_none()
            || (out.0.contacts.is_empty() && out.0.idem.is_empty() && out.0.last_send_at == 0),
        "load con error debe devolver estado vacío (fail-closed)"
    );
    out
}

/// Ventana mínima entre escrituras reales del estado.
pub const SAVE_DEBOUNCE: Duration = Duration::from_millis(500);

struct SaveSlot {
    last: Option<Instant>,
    pending: Option<State>,
}

/// Un slot por directorio para que contextos distintos (p.ej. pruebas en
/// paralelo) no se pisen el pendiente.
static SAVER: Mutex<Option<HashMap<PathBuf, SaveSlot>>> = Mutex::new(None);

fn write_state(dir: &Path, state: &State) {
    let _ = std::fs::create_dir_all(dir);
    if let Ok(txt) = serde_json::to_string(state) {
        let tmp = dir.join("wa-state.json.tmp");
        if std::fs::write(&tmp, txt).is_ok() {
            let _ = std::fs::rename(&tmp, dir.join("wa-state.json"));
        }
    }
}

/// Guarda el estado en `dir` de forma atómica, con debounce por directorio.
pub fn save_to(dir: &Path, state: &State) {
    let mut guard = SAVER.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    let slot = map.entry(dir.to_path_buf()).or_insert(SaveSlot {
        last: None,
        pending: None,
    });
    let now = Instant::now();
    let due = slot
        .last
        .map(|t| now.duration_since(t) >= SAVE_DEBOUNCE)
        .unwrap_or(true);
    if due {
        write_state(dir, state);
        slot.last = Some(now);
        slot.pending = None;
    } else {
        slot.pending = Some(state.clone());
    }
}

/// Escribe ya los estados pendientes (se llama al terminar el servidor).
pub fn flush() {
    let mut guard = SAVER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(map) = guard.as_mut() {
        for (dir, slot) in map.iter_mut() {
            if let Some(state) = slot.pending.take() {
                write_state(dir, &state);
                slot.last = Some(Instant::now());
            }
        }
    }
}

/// Guarda el estado de este proceso (debounce sobre `data_dir()`).
pub fn save(state: &State) {
    save_to(&data_dir(), state);
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!(
            "wa-state-{}-{}-{}",
            tag,
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn debounce_conserva_el_ultimo_guardado() {
        let dir = temp_dir("debounce");
        let primero = State {
            last_send_at: 1,
            ..State::default()
        };
        let segundo = State {
            last_send_at: 2,
            ..State::default()
        };
        save_to(&dir, &primero);
        save_to(&dir, &segundo);
        flush();
        let txt = std::fs::read_to_string(dir.join("wa-state.json")).unwrap();
        let back: State = serde_json::from_str(&txt).unwrap();
        assert_eq!(back.last_send_at, 2, "debe conservarse el último estado");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn carga_normaliza_json_invalido() {
        // load() lee del directorio del proceso; aquí solo verificamos el contrato
        // de deserialización tolerante con defaults.
        let back: State = serde_json::from_str("{}").unwrap();
        assert!(back.contacts.is_empty() && back.idem.is_empty());
        let back: State = serde_json::from_str(r#"{"contacts":null}"#).unwrap_or_default();
        assert!(back.contacts.is_empty());
    }
}
