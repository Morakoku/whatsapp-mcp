//! campaign_run - ejecución de campañas: cada una guarda en `audit/campaigns/<id>.json`
//! qué salió, qué se omitió y por qué. Se puede pausar, reanudar, cancelar y consultar.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::campaign::{self, DateTime};
use crate::dispatch::{self, Ctx, ToolOut};
use crate::{assistant, messages, util};

/// Un mensaje a alguien con quien ya se habló hoy no es reactivación: se omite.
const RECENT_CHAT_MS: u64 = 24 * 3600 * 1000;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Item {
    pub contact: String,
    pub name: String,
    pub text: String,
    pub photo: Option<String>,
    pub scheduled_at: String,
    /// Cuándo escribió el cliente por última vez (sin esto no se le escribe).
    pub last_inbound_at: String,
    /// pendiente, enviando, enviado, omitido, fallido o dudoso.
    pub estado: String,
    pub detalle: String,
    pub enviado_at: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Run {
    pub id: String,
    pub created_at: String,
    pub items: Vec<Item>,
}

fn dir(ctx: &Ctx) -> PathBuf {
    ctx.data_dir.join("campaigns")
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn save(ctx: &Ctx, run: &Run) -> Result<(), String> {
    let value = serde_json::to_value(run).map_err(|e| e.to_string())?;
    assistant::save_json(&dir(ctx).join(format!("{}.json", run.id)), &value)
}

fn load(ctx: &Ctx, id: &str) -> Result<Run, String> {
    if !valid_id(id) {
        return Err(format!("campaignId inválido: \"{id}\"."));
    }
    let path = dir(ctx).join(format!("{id}.json"));
    let txt = std::fs::read_to_string(&path)
        .map_err(|e| format!("No se pudo leer la campaña {id}: {e}"))?;
    serde_json::from_str(&txt).map_err(|e| format!("Campaña {id} ilegible: {e}"))
}

/// Orden vigente: `activa`, `pausada` o `cancelada`. Va en su propio archivo para que
/// pausar no compita con el envío, que reescribe la campaña.
fn control(ctx: &Ctx, id: &str) -> String {
    std::fs::read_to_string(dir(ctx).join(format!("{id}.control")))
        .map(|t| t.trim().to_string())
        .unwrap_or_else(|_| "activa".into())
}

/// Convierte la cola de `wa_campaign_plan` en una campaña nueva.
fn from_queue(queue: &Value) -> Result<Run, String> {
    let msgs = campaign::parse_send_queue(queue)?;
    let now = DateTime::now();
    let items = msgs
        .into_iter()
        .map(|m| Item {
            contact: m.contact,
            name: m.name,
            text: m.text,
            photo: m.photo,
            scheduled_at: m.scheduled_at,
            last_inbound_at: m.last_inbound_at,
            estado: "pendiente".into(),
            ..Item::default()
        })
        .collect();
    Ok(Run {
        id: format!(
            "c-{}-{:03}",
            assistant::compact_timestamp(now.local_parts()),
            now.ms.rem_euclid(1000)
        ),
        created_at: now.to_iso_utc(),
        items,
    })
}

/// Qué hacer con un mensaje antes de enviarlo.
enum Check {
    Go,
    Skip(String),
    Stop(String),
}

fn check(ctx: &Ctx, item: &Item, cooldown_days: f64, max_per_day: i64) -> Check {
    if DateTime::parse(&item.last_inbound_at).is_none() {
        return Check::Skip("sin historial entrante: no consta que el cliente haya escrito".into());
    }
    let now = DateTime::now();
    let history = match campaign::load_state_checked(&ctx.data_dir.join("campaign-state.json")) {
        Ok(s) => s,
        Err(e) => return Check::Stop(e),
    };
    if campaign::state_is_opt_out(&history, &item.contact) {
        return Check::Skip("opt-out".into());
    }
    if campaign::contact_in_cooldown(&history, &item.contact, now, cooldown_days) {
        return Check::Skip("cooldown de campaña".into());
    }
    if campaign::remaining_today(&history, now, max_per_day) <= 0 {
        return Check::Stop("límite diario de campaña alcanzado".into());
    }
    if dispatch::sent_within(ctx, &item.contact, RECENT_CHAT_MS) {
        return Check::Skip("ya se le escribió en las últimas 24 h".into());
    }
    match dispatch::check_policy(ctx, &item.contact, false) {
        Err(b) if b.global => return Check::Stop(b.text),
        Err(b) => return Check::Skip(b.text),
        Ok(()) => {}
    }
    if let Some(photo) = &item.photo {
        if let Err(e) = dispatch::check_file(ctx, photo, 100 * 1024 * 1024) {
            return Check::Skip(format!("foto no válida: {e}"));
        }
    }
    Check::Go
}

/// Mira el chat antes de escribir: si el cliente pidió la baja o nunca escribió, se omite.
fn check_chat(ctx: &Ctx, item: &Item, key: &str) -> Check {
    const LOOK: usize = 12;
    let msgs = match dispatch::read_messages(ctx, &item.contact, LOOK, 0, key) {
        Ok((_, m)) => m,
        Err(e) if util::error_code_for(&e) == "WA_CHAT_NOT_FOUND" => return Check::Skip(e),
        Err(e) => return Check::Stop(format!("no se pudo leer el chat antes de enviar: {e}")),
    };
    if let Some(notice) = messages::stop_notice(&msgs, &item.contact) {
        return Check::Skip(notice);
    }
    if msgs.is_empty() {
        return Check::Skip("no se ve ningún mensaje en su chat".into());
    }
    // Se ve el chat entero, se sabe de quién es cada mensaje y ninguno es suyo.
    let known = msgs.iter().all(|m| m.autor.is_some());
    if known && msgs.len() < LOOK && !msgs.iter().any(messages::Msg::is_incoming) {
        return Check::Skip("el cliente nunca ha escrito en este chat".into());
    }
    Check::Go
}

fn lock(ctx: &Ctx) -> Result<std::fs::File, String> {
    let _ = std::fs::create_dir_all(&ctx.data_dir);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(ctx.data_dir.join("wa-campaign.lock"))
        .map_err(|e| format!("No se pudo reservar la campaña: {e}"))?;
    file.try_lock().map_err(|_| {
        "Ya hay una campaña enviándose. Consulta wa_campaign_report o páusala con wa_campaign_control."
            .to_string()
    })?;
    Ok(file)
}

/// Espera hasta la hora del mensaje, atenta a pausas y cancelaciones.
fn wait_turn(ctx: &Ctx, id: &str, wait_ms: i64, key: &str) -> Result<(), String> {
    let end = std::time::Instant::now() + Duration::from_millis(wait_ms.max(0) as u64);
    loop {
        if ctx.is_cancelled(key) {
            return Err("petición cancelada".into());
        }
        let order = control(ctx, id);
        if order != "activa" {
            return Err(format!("campaña {order}"));
        }
        let left = end.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return Ok(());
        }
        std::thread::sleep(left.min(Duration::from_millis(500)));
    }
}

pub fn send(ctx: &Ctx, a: &Value, dry: bool, key: &str) -> ToolOut {
    let id = a.get("campaignId").and_then(Value::as_str).unwrap_or("");
    let loaded = if id.is_empty() {
        from_queue(a.get("queue").unwrap_or(&Value::Null))
    } else {
        load(ctx, id)
    };
    let mut run = match loaded {
        Ok(r) => r,
        Err(e) => return ToolOut::err(e),
    };
    if run.items.is_empty() {
        return ToolOut::err(
            "La cola de campaña está vacía: planifica primero con wa_campaign_plan.",
        );
    }
    let int =
        |k: &str, min, max, def| util::clamp_int(a.get(k).and_then(Value::as_i64), min, max, def);
    let max_wait_ms = int("maxWaitSeconds", 0, 3600, 300) * 1000;
    let max_per_day = int("maxPerDay", 1, 10_000, 20);
    let cooldown_days = a
        .get("cooldownDays")
        .and_then(Value::as_f64)
        .map(|v| v.max(0.0))
        .unwrap_or(30.0);
    // Una campaña cada vez, también entre servidores; mientras espera no ocupa el turno
    // de envío, así que se puede seguir escribiendo a otros.
    let _one = match lock(ctx) {
        Ok(f) => f,
        Err(e) => return ToolOut::err(e),
    };
    for item in &mut run.items {
        // El programa se cerró a mitad de este envío: no se sabe si salió, no se repite.
        if item.estado == "enviando" {
            item.estado = "dudoso".into();
            item.detalle = "el programa se cerró durante el envío; revisa el chat".into();
        }
    }
    if !dry {
        let order = control(ctx, &run.id);
        if order != "activa" {
            return ToolOut::err(format!(
                "La campaña {} está {order}: usa wa_campaign_control.",
                run.id
            ));
        }
        if let Err(e) = save(ctx, &run) {
            return ToolOut::err(e);
        }
    }
    let pending: Vec<usize> = (0..run.items.len())
        .filter(|i| run.items[*i].estado == "pendiente")
        .collect();
    let batch = campaign::batch_limit(a.get("maxBatch").and_then(Value::as_i64), pending.len());
    let mut lines: Vec<String> = Vec::new();
    let mut failure: Option<String> = None;
    let (mut sent, mut skipped) = (0, 0);
    for (n, i) in pending.iter().copied().take(batch).enumerate() {
        let item = run.items[i].clone();
        let label = format!("{}/{} {}", n + 1, batch, item.contact);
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
        // Primero lo que no depende de la hora: no se espera por alguien que se va a omitir.
        let mut verdict = if dry {
            Check::Go
        } else {
            check(ctx, &item, cooldown_days, max_per_day)
        };
        let mut guard = None;
        if matches!(verdict, Check::Go) {
            if let Err(e) = wait_turn(ctx, &run.id, if dry { 0 } else { wait }, key) {
                lines.push(format!("- {label}: no enviado ({e})"));
                break;
            }
            guard = Some(ctx.send_lock.lock().unwrap_or_else(|e| e.into_inner()));
            if !dry {
                // Las reglas pudieron cambiar durante la espera.
                ctx.cfg.refresh();
                verdict = check(ctx, &item, cooldown_days, max_per_day);
                if matches!(verdict, Check::Go) {
                    verdict = check_chat(ctx, &item, key);
                }
            }
        }
        match verdict {
            Check::Go => {}
            Check::Skip(why) => {
                lines.push(format!("- {label}: omitido ({why})"));
                skipped += 1;
                run.items[i].estado = "omitido".into();
                run.items[i].detalle = why;
                let _ = save(ctx, &run);
                continue;
            }
            Check::Stop(why) => {
                lines.push(format!("- {label}: no enviado ({why})"));
                break;
            }
        }
        if !dry {
            dispatch::throttle(ctx);
            run.items[i].estado = "enviando".into();
            if let Err(e) = save(ctx, &run) {
                return ToolOut::err(e);
            }
        }
        let out = match &item.photo {
            Some(photo) => dispatch::app_send_file(ctx, &item.contact, photo, &item.text, dry, key),
            None => dispatch::app_send(ctx, &item.contact, &item.text, dry, key),
        };
        let out = if dry {
            out
        } else {
            dispatch::settle_doubt(ctx, out, key)
        };
        let doubtful = out.is_error && dispatch::maybe_sent(&out.text);
        if !dry && (!out.is_error || doubtful) {
            dispatch::register_send(ctx, &item.contact);
            let file = ctx.data_dir.join("campaign-state.json");
            let saved = campaign::load_state_checked(&file).and_then(|mut st| {
                campaign::record_send(&mut st, &item.contact, DateTime::now());
                campaign::save_state(&file, &st)
            });
            if let Err(e) = saved {
                lines.push(format!(
                    "- aviso: no se pudo guardar campaign-state.json: {e}"
                ));
                failure = Some(e);
            }
            run.items[i].enviado_at = DateTime::now().to_iso_utc();
        }
        drop(guard);
        let not_found = out.code.as_deref() == Some("WA_CHAT_NOT_FOUND");
        if !dry {
            run.items[i].estado = match (out.is_error, doubtful) {
                (false, _) => "enviado",
                (true, true) => "dudoso",
                (true, false) => "fallido",
            }
            .into();
            run.items[i].detalle = if out.is_error {
                util::truncate(&out.text, 300)
            } else {
                String::new()
            };
            if let Err(e) = save(ctx, &run) {
                failure = Some(e);
            }
        }
        if out.is_error {
            lines.push(format!("- {label}: falló: {}", out.text));
            if not_found {
                skipped += 1;
                continue;
            }
            failure = Some(out.text);
        } else {
            sent += 1;
            lines.push(format!(
                "- {label}: enviado{}",
                if dry { " (dryRun; no se registra)" } else { "" }
            ));
        }
        if failure.is_some() {
            break;
        }
    }
    let left = run.items.iter().filter(|i| i.estado == "pendiente").count();
    let tail = if dry {
        " [dryRun]".to_string()
    } else {
        format!("; quedan {left} pendiente(s), campaignId {}", run.id)
    };
    let body = lines.join("\n");
    let mut out = match failure {
        Some(e) => ToolOut::err(format!("Campaña detenida con progreso parcial ({sent} enviado(s), {skipped} omitido(s)){tail}: {e}\n{body}")),
        None => ToolOut::ok(format!("Campaña procesada (lote {batch}/{}): {sent} enviado(s), {skipped} omitido(s){tail}:\n{body}", pending.len())),
    };
    if !dry {
        out.extra = Some(json!({ "campaignId": run.id, "pendientes": left }));
    }
    out
}

/// Pausa, reanuda o cancela. Tiene efecto antes del siguiente mensaje.
pub fn set_control(ctx: &Ctx, id: &str, action: &str) -> Result<String, String> {
    let order = match action {
        "pause" => "pausada",
        "resume" => "activa",
        "cancel" => "cancelada",
        _ => return Err("\"action\" debe ser pause, resume o cancel.".into()),
    };
    load(ctx, id)?;
    if control(ctx, id) == "cancelada" && order != "cancelada" {
        return Err(format!(
            "La campaña {id} se canceló: planifica una nueva con wa_campaign_plan."
        ));
    }
    std::fs::write(dir(ctx).join(format!("{id}.control")), order)
        .map_err(|e| format!("No se pudo escribir el control de la campaña: {e}"))?;
    Ok(format!(
        "Campaña {id} {order}.{}",
        if order == "activa" {
            " Continúa con wa_campaign_send."
        } else {
            ""
        }
    ))
}

fn list(ctx: &Ctx) -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(dir(ctx))
        .map(|d| {
            d.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    name.strip_suffix(".json").map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids.reverse();
    ids
}

/// Informe de una campaña (o la lista de todas). Con `check_replies` abre los chats
/// enviados para ver quién respondió.
pub fn report(ctx: &Ctx, id: &str, check_replies: bool, key: &str) -> Result<Value, String> {
    if id.is_empty() {
        let all: Vec<Value> = list(ctx)
            .iter()
            .take(50)
            .map(|id| json!({ "campaignId": id, "control": control(ctx, id) }))
            .collect();
        return Ok(json!({ "campañas": all }));
    }
    let run = load(ctx, id)?;
    let count = |e: &str| run.items.iter().filter(|i| i.estado == e).count();
    let mut detail = Vec::new();
    let (mut replied, mut unread) = (Vec::new(), 0);
    for item in &run.items {
        let mut row =
            json!({ "contacto": item.contact, "nombre": item.name, "estado": item.estado });
        if !item.detalle.is_empty() {
            row["detalle"] = json!(item.detalle);
        }
        if !item.enviado_at.is_empty() {
            row["enviadoAt"] = json!(item.enviado_at);
        }
        if check_replies && item.estado == "enviado" {
            match dispatch::read_messages(ctx, &item.contact, 20, 0, key) {
                Ok((_, msgs)) => {
                    let after = msgs
                        .iter()
                        .rposition(|m| {
                            let (a, b) = (util::fold(&m.texto), util::fold(&item.text));
                            !b.is_empty() && a.contains(&b)
                        })
                        .map(|i| &msgs[i + 1..]);
                    match after {
                        Some(rest) if rest.iter().any(messages::Msg::is_incoming) => {
                            replied.push(item.contact.clone());
                            row["respondio"] = json!(true);
                            if let Some(n) = messages::stop_notice(rest, &item.contact) {
                                row["aviso"] = json!(n);
                            }
                        }
                        Some(rest) if rest.iter().all(|m| m.autor.is_some()) => {
                            row["respondio"] = json!(false)
                        }
                        // El mensaje ya no está a la vista o no se distingue el autor.
                        _ => unread += 1,
                    }
                }
                Err(e) => {
                    unread += 1;
                    row["aviso"] = json!(format!("no se pudo revisar: {e}"));
                }
            }
        }
        detail.push(row);
    }
    let mut out = json!({
        "campaignId": run.id, "creada": run.created_at, "control": control(ctx, id),
        "total": run.items.len(), "enviados": count("enviado"), "omitidos": count("omitido"),
        "fallidos": count("fallido"), "dudosos": count("dudoso"), "pendientes": count("pendiente"),
        "detalle": detail
    });
    if check_replies {
        out["respuestas"] = json!(replied.len());
        out["sinPoderComprobar"] = json!(unread);
    }
    Ok(out)
}
