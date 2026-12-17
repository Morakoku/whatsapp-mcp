//! state - estado persistente (cooldowns, contadores y claves idempotentes) en audit/wa-state.json.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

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
pub fn load() -> (State, Option<String>) {
    match std::fs::read_to_string(state_path()) {
        Ok(txt) => match serde_json::from_str(&txt) {
            Ok(s) => (s, None),
            Err(e) => (
                State::default(),
                Some(format!("wa-state.json ilegible: {e}")),
            ),
        },
        Err(_) => (State::default(), None),
    }
}

/// Guarda el estado de forma atómica (temporal + rename) para no corromperlo a mitad de escritura.
pub fn save(state: &State) {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(txt) = serde_json::to_string(state) {
        let tmp = dir.join("wa-state.json.tmp");
        if std::fs::write(&tmp, txt).is_ok() {
            let _ = std::fs::rename(&tmp, state_path());
        }
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
