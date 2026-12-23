//! schedule - mensajes sueltos programados (`audit/wa-schedule.json`).
//!
//! Los envía un hilo del propio servidor, así que solo salen mientras esté abierto. Si se
//! abre tarde, lo atrasado más de una hora se marca `vencido` en vez de enviarse a deshora.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::assistant::save_json;
use crate::campaign::DateTime;
use crate::dispatch::{self, Ctx};
use crate::util;

const LATE_MS: i64 = 60 * 60 * 1000;
const MAX_AHEAD_MS: i64 = 366 * 24 * 60 * 60 * 1000;
/// Un envío que sigue en curso pasado este tiempo es de un servidor que se cerró.
const STUCK_MS: i64 = 15 * 60 * 1000;
const POLL: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Item {
    pub id: String,
    pub to: String,
    pub text: String,
    pub at: String,
    /// pendiente, enviando, enviado, fallido, dudoso, vencido o cancelado.
    pub estado: String,
    pub detalle: String,
    /// Último cambio de estado.
    pub updated_at: String,
}

fn file(dir: &Path) -> PathBuf {
    dir.join("wa-schedule.json")
}

fn read(dir: &Path) -> Result<Vec<Item>, String> {
    match std::fs::read_to_string(file(dir)) {
        Ok(t) => serde_json::from_str(&t).map_err(|e| format!("wa-schedule.json ilegible: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("wa-schedule.json ilegible: {e}")),
    }
}

/// Lee, cambia y guarda con el archivo reservado: puede haber varios servidores abiertos
/// y cada mensaje debe salir una sola vez.
fn update<T>(dir: &Path, f: impl FnOnce(&mut Vec<Item>) -> Result<T, String>) -> Result<T, String> {
    let _ = std::fs::create_dir_all(dir);
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("wa-schedule.lock"))
        .map_err(|e| format!("No se pudo reservar la agenda: {e}"))?;
    lock.lock()
        .map_err(|e| format!("No se pudo reservar la agenda: {e}"))?;
    let mut items = read(dir)?;
    let before = items.clone();
    let out = f(&mut items)?;
    if items != before {
        save_json(&file(dir), &json!(items))?;
    }
    Ok(out)
}

fn mark(item: &mut Item, estado: &str, detalle: String, now: DateTime) {
    item.estado = estado.to_string();
    item.detalle = detalle;
    item.updated_at = now.to_iso_utc();
}

pub fn list(dir: &Path) -> Result<Vec<Item>, String> {
    read(dir)
}

/// Comprueba la fecha de un mensaje programado.
pub fn parse_when(at: &str, now: DateTime) -> Result<DateTime, String> {
    let when = DateTime::parse(at).filter(|_| at.contains(':')).ok_or(
        "\"at\" debe ser fecha y hora, p. ej. 2026-12-24T09:00 (hora de este PC) o con zona (…-05:00).",
    )?;
    if when.ms <= now.ms {
        return Err(format!("La fecha {at} ya pasó."));
    }
    if when.ms - now.ms > MAX_AHEAD_MS {
        return Err("Solo se puede programar hasta un año por delante.".to_string());
    }
    Ok(when)
}

pub fn add(dir: &Path, to: &str, text: &str, at: &str) -> Result<Item, String> {
    let now = DateTime::now();
    let when = parse_when(at, now)?;
    update(dir, |items| {
        let base = format!(
            "p-{}",
            crate::assistant::compact_timestamp(now.local_parts())
        );
        let id = (0..)
            .map(|n| format!("{base}-{n}"))
            .find(|id| items.iter().all(|i| i.id != *id))
            .unwrap_or(base.clone());
        let mut item = Item {
            id,
            to: to.to_string(),
            text: text.to_string(),
            at: when.to_iso_utc(),
            ..Item::default()
        };
        mark(&mut item, "pendiente", String::new(), now);
        items.push(item.clone());
        Ok(item)
    })
}

pub fn cancel(dir: &Path, id: &str) -> Result<Item, String> {
    update(dir, |items| {
        let item = items
            .iter_mut()
            .find(|i| i.id == id)
            .ok_or_else(|| format!("No hay ningún mensaje programado con id \"{id}\"."))?;
        if item.estado != "pendiente" {
            return Err(format!(
                "El mensaje {id} ya no se puede cancelar: está {}.",
                item.estado
            ));
        }
        mark(item, "cancelado", String::new(), DateTime::now());
        Ok(item.clone())
    })
}

/// Reserva el siguiente mensaje al que le toca salir y arregla los atrasados.
fn claim(dir: &Path, now: DateTime) -> Result<Option<Item>, String> {
    if !file(dir).exists() {
        return Ok(None);
    }
    update(dir, |items| {
        for item in items.iter_mut() {
            let age = |t: &str| {
                DateTime::parse(t)
                    .map(|t| now.ms - t.ms)
                    .unwrap_or(i64::MAX)
            };
            if item.estado == "enviando" && age(&item.updated_at) > STUCK_MS {
                let why = "el servidor se cerró durante el envío; revisa el chat".to_string();
                mark(item, "dudoso", why, now);
            }
            if item.estado != "pendiente" || age(&item.at) < 0 {
                continue;
            }
            if age(&item.at) > LATE_MS {
                let why = "el servidor no estaba abierto a su hora".to_string();
                mark(item, "vencido", why, now);
                continue;
            }
            mark(item, "enviando", String::new(), now);
            return Ok(Some(item.clone()));
        }
        Ok(None)
    })
}

/// Envía los mensajes a los que ya les toca, con las mismas reglas que un envío normal.
pub fn tick(ctx: &Ctx) {
    ctx.cfg.refresh();
    if ctx.cfg.no_send || ctx.cfg.read_only {
        return;
    }
    while let Ok(Some(item)) = claim(&ctx.data_dir, DateTime::now()) {
        let key = format!("programado-{}", item.id);
        let args = json!({
            "to": item.to, "text": item.text, "confirm": true, "idempotencyKey": key
        });
        let out = dispatch::dispatch(ctx, "wa_send_text", &args, &key);
        let estado = match (out.is_error, dispatch::maybe_sent(&out.text)) {
            (false, _) => "enviado",
            (true, true) => "dudoso",
            (true, false) => "fallido",
        };
        let saved = update(&ctx.data_dir, |items| {
            if let Some(i) = items.iter_mut().find(|i| i.id == item.id) {
                mark(i, estado, util::truncate(&out.text, 300), DateTime::now());
            }
            Ok(())
        });
        if saved.is_err() {
            return;
        }
    }
}

/// Arranca el hilo que envía los programados mientras el servidor esté abierto.
pub fn spawn(ctx: Arc<Ctx>) {
    std::thread::spawn(move || loop {
        tick(&ctx);
        std::thread::sleep(POLL);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_mensaje_sale_una_vez_y_nunca_a_deshora() {
        let dir = std::env::temp_dir().join(format!("wa-sched-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let now = DateTime::now();
        let at = |ms: i64| DateTime::from_millis(now.ms + ms).to_iso_utc();
        let a = add(&dir, "Ana", "hola", &at(60_000)).unwrap();
        let b = add(&dir, "Beto", "hola", &at(120_000)).unwrap();
        assert_ne!(a.id, b.id);
        assert!(add(&dir, "Ana", "x", &at(-1000)).is_err());
        assert!(add(&dir, "Ana", "x", "2999-01-01").is_err());

        let later = |ms: i64| DateTime::from_millis(now.ms + ms);
        assert!(claim(&dir, now).unwrap().is_none());
        assert_eq!(claim(&dir, later(61_000)).unwrap().unwrap().id, a.id);
        assert!(
            claim(&dir, later(61_000)).unwrap().is_none(),
            "ya reservado"
        );
        assert!(cancel(&dir, &a.id).is_err());

        // Dos horas después: el segundo venció y el primero quedó en duda.
        assert!(claim(&dir, later(2 * LATE_MS)).unwrap().is_none());
        let states: Vec<String> = list(&dir).unwrap().into_iter().map(|i| i.estado).collect();
        assert_eq!(states, ["dudoso", "vencido"]);
        let c = add(&dir, "Eva", "hola", &at(60_000)).unwrap();
        assert_eq!(cancel(&dir, &c.id).unwrap().estado, "cancelado");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
