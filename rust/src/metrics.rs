//! metrics - contadores de uso por herramienta, errores por código WA_* y
//! percentiles de duración (p50/p95) sobre un ring buffer persistido en
//! `audit/wa-metrics.json`.
//!
//! Cada `tools/call` que atiende el servidor MCP deja un registro; el resumen
//! que devuelve la herramienta `wa_metrics` se calcula al pedirlo. El buffer
//! tiene capacidad fija (los registros más viejos se descartan) y se protege
//! con un `Mutex`, igual que el resto del estado.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// Entradas conservadas en el ring buffer.
pub const CAPACITY: usize = 500;

/// Una llamada a herramienta registrada.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CallRecord {
    pub tool: String,
    pub ms: u64,
    #[serde(default)]
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default)]
    pub ts: u64,
}

/// Contenido persistido del ring buffer.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Metrics {
    #[serde(default)]
    pub calls: Vec<CallRecord>,
}

/// Ring buffer en memoria + archivo JSON donde se vuelca.
pub struct MetricsLog {
    path: PathBuf,
    inner: Mutex<Metrics>,
}

/// Percentil con rango más cercano (nearest-rank) sobre datos ya ordenados.
///
/// — Requires: `sorted` ordenado ascendente y `p` finito (los llamantes pasan 50/95).
/// — Ensures: el resultado es un elemento de `sorted` (0 si está vacío).
pub fn percentile(sorted: &[u64], p: f64) -> u64 {
    debug_assert!(p.is_finite(), "percentile con p no finito");
    debug_assert!(
        sorted.windows(2).all(|w| w[0] <= w[1]),
        "percentile requiere datos ordenados"
    );
    if sorted.is_empty() {
        return 0;
    }
    let p = p.clamp(0.0, 100.0);
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    let out = sorted[rank.clamp(1, sorted.len()) - 1];
    debug_assert!(sorted.contains(&out));
    out
}

fn save_snapshot(path: &Path, metrics: &Metrics) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(txt) = serde_json::to_string(metrics) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, txt).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

impl MetricsLog {
    /// Carga el archivo si existe (tolerando JSON inválido) y recorta al aforo.
    pub fn load(path: PathBuf) -> Self {
        let mut calls = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<Metrics>(&t).ok())
            .map(|m| m.calls)
            .unwrap_or_default();
        if calls.len() > CAPACITY {
            let extra = calls.len() - CAPACITY;
            calls.drain(..extra);
        }
        MetricsLog {
            path,
            inner: Mutex::new(Metrics { calls }),
        }
    }

    /// Registra una llamada y persiste el buffer (atómico: temporal + rename).
    pub fn record(&self, tool: &str, ms: u64, ok: bool, code: Option<&str>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.calls.push(CallRecord {
            tool: tool.to_string(),
            ms,
            ok,
            code: code.map(str::to_string),
            ts: crate::state::now_ms(),
        });
        if guard.calls.len() > CAPACITY {
            let extra = guard.calls.len() - CAPACITY;
            guard.calls.drain(..extra);
        }
        let snapshot = guard.clone();
        drop(guard);
        save_snapshot(&self.path, &snapshot);
    }

    /// Resumen para `wa_metrics`: uso por herramienta, errores por código y p50/p95.
    pub fn summary(&self) -> Value {
        let calls = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .calls
            .clone();
        let total = calls.len();
        let mut by_tool: BTreeMap<String, Vec<u64>> = BTreeMap::new();
        let mut tool_errors: BTreeMap<String, usize> = BTreeMap::new();
        let mut errors_by_code: BTreeMap<String, usize> = BTreeMap::new();
        let mut durations: Vec<u64> = Vec::with_capacity(total);
        for c in &calls {
            by_tool.entry(c.tool.clone()).or_default().push(c.ms);
            durations.push(c.ms);
            if !c.ok {
                *tool_errors.entry(c.tool.clone()).or_insert(0) += 1;
                let code = c.code.clone().unwrap_or_else(|| "WA_ERROR".to_string());
                *errors_by_code.entry(code).or_insert(0) += 1;
            }
        }
        let tools: Map<String, Value> = by_tool
            .into_iter()
            .map(|(name, mut ds)| {
                ds.sort_unstable();
                let errors = tool_errors.get(&name).copied().unwrap_or(0);
                (
                    name,
                    json!({
                        "count": ds.len(),
                        "errors": errors,
                        "p50Ms": percentile(&ds, 50.0),
                        "p95Ms": percentile(&ds, 95.0)
                    }),
                )
            })
            .collect();
        durations.sort_unstable();
        json!({
            "totalCalls": total,
            "byTool": tools,
            "errorsByCode": errors_by_code,
            "durations": {
                "p50Ms": percentile(&durations, 50.0),
                "p95Ms": percentile(&durations, 95.0)
            },
            "ringBuffer": { "size": total, "capacity": CAPACITY },
            "oldestTs": calls.first().map(|c| c.ts).unwrap_or(0)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_dir(tag: &str) -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!(
            "wa-metrics-{}-{}-{}",
            tag,
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn percentil_nearest_rank() {
        assert_eq!(percentile(&[], 50.0), 0);
        assert_eq!(percentile(&[10], 95.0), 10);
        let sorted = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100];
        assert_eq!(percentile(&sorted, 50.0), 50);
        assert_eq!(percentile(&sorted, 95.0), 100);
        assert_eq!(percentile(&sorted, 0.0), 10);
    }

    #[test]
    fn ring_buffer_acotado_y_persistente() {
        let dir = temp_dir("ring");
        let path = dir.join("wa-metrics.json");
        let log = MetricsLog::load(path.clone());
        for i in 0..(CAPACITY + 7) {
            log.record(
                "wa_demo",
                i as u64,
                i % 2 == 0,
                if i % 2 == 0 { None } else { Some("WA_ERROR") },
            );
        }
        let summary = log.summary();
        assert_eq!(summary["totalCalls"], CAPACITY);
        assert_eq!(summary["byTool"]["wa_demo"]["count"], CAPACITY);
        assert_eq!(summary["ringBuffer"]["capacity"], CAPACITY);
        assert!(summary["durations"]["p95Ms"].as_u64().unwrap() > 0);

        let reloaded = MetricsLog::load(path);
        assert_eq!(reloaded.summary()["totalCalls"], CAPACITY);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn resumen_agrupa_errores_por_codigo() {
        let dir = temp_dir("codes");
        let log = MetricsLog::load(dir.join("wa-metrics.json"));
        log.record("wa_send_text", 12, true, None);
        log.record("wa_send_text", 20, false, Some("WA_TIMEOUT"));
        log.record("wa_read_chat", 30, false, Some("WA_TIMEOUT"));
        log.record("wa_read_chat", 40, false, Some("WA_APP_NOT_OPEN"));
        let s = log.summary();
        assert_eq!(s["totalCalls"], 4);
        assert_eq!(s["errorsByCode"]["WA_TIMEOUT"], 2);
        assert_eq!(s["errorsByCode"]["WA_APP_NOT_OPEN"], 1);
        assert_eq!(s["byTool"]["wa_send_text"]["errors"], 1);
        assert_eq!(s["byTool"]["wa_read_chat"]["count"], 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
