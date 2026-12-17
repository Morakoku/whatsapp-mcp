//! runners - ejecución de subprocesos (PowerShell para la app, CLI browse para la web)
//! con captura de salida acotada, timeout con kill del árbol y cancelación por PID.

use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Registro compartido de procesos en vuelo: clave de petición -> PID.
pub type Registry = Arc<Mutex<HashMap<String, u32>>>;

/// Tope de salida por proceso (evita agotar memoria con un proceso charlatán).
const MAX_OUTPUT: u64 = 20 * 1024 * 1024;
/// Plazo para recoger la salida restante tras terminar el proceso.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(3);

pub fn new_registry() -> Registry {
    Arc::new(Mutex::new(HashMap::new()))
}

fn kill_tree(pid: u32) {
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Mata el proceso asociado a una petición cancelada.
pub fn cancel(reg: &Registry, key: &str) {
    let pid = reg.lock().ok().and_then(|mut m| m.remove(key));
    if let Some(pid) = pid {
        kill_tree(pid);
    }
}

/// Raíz del repo: donde viven wa.ps1, wa-config.json y audit/ (ver config::root_dir).
pub fn wa_ps1_path() -> Option<PathBuf> {
    let p = crate::config::root_dir().join("wa.ps1");
    if p.exists() {
        Some(p)
    } else {
        None
    }
}

pub fn browse_bin() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("BROWSE_BIN") {
        let pb = PathBuf::from(p);
        if pb.exists() {
            return Some(pb);
        }
    }
    let home = std::env::var("USERPROFILE").ok()?;
    let p = PathBuf::from(home)
        .join(".local")
        .join("bin")
        .join("browse.exe");
    if p.exists() {
        Some(p)
    } else {
        None
    }
}

/// Ejecuta un comando, registra su PID bajo `key` y aplica timeout.
pub fn run(
    mut cmd: Command,
    timeout: Duration,
    key: &str,
    reg: &Registry,
) -> Result<String, String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("No se pudo iniciar el proceso: {e}"))?;
    let pid = child.id();
    if let Ok(mut m) = reg.lock() {
        m.insert(key.to_string(), pid);
    }

    // Lectores en hilos que envían la salida por canal (nunca se bloquea el hilo principal).
    let (tx, rx) = std::sync::mpsc::channel::<(&'static str, String)>();
    if let Some(so) = child.stdout.take() {
        let t = tx.clone();
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = so.take(MAX_OUTPUT).read_to_string(&mut s);
            let _ = t.send(("out", s));
        });
    }
    if let Some(se) = child.stderr.take() {
        let t = tx.clone();
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = se.take(MAX_OUTPUT).read_to_string(&mut s);
            let _ = t.send(("err", s));
        });
    }
    drop(tx);

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if start.elapsed() > timeout {
                    kill_tree(pid);
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Ok(mut m) = reg.lock() {
                        m.remove(key);
                    }
                    return Err("Timeout: el proceso tardó demasiado.".to_string());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                if let Ok(mut m) = reg.lock() {
                    m.remove(key);
                }
                return Err(format!("Error esperando el proceso: {e}"));
            }
        }
    };
    if let Ok(mut m) = reg.lock() {
        m.remove(key);
    }

    // Recoger salida con plazo: si un nieto heredó los pipes, no colgarse.
    let mut out = String::new();
    let mut err = String::new();
    let deadline = Instant::now() + DRAIN_TIMEOUT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        match rx.recv_timeout(left) {
            Ok(("out", s)) => out = s,
            Ok((_, s)) => err = s,
            Err(_) => break,
        }
    }

    if status.success() {
        Ok(out)
    } else {
        let msg = if !err.trim().is_empty() { err } else { out };
        Err(msg.trim().to_string())
    }
}
