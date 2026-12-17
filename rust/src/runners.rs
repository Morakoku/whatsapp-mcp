//! runners - ejecución de subprocesos (PowerShell para la app, CLI browse para la web)
//! con captura de salida, timeout y cancelación por PID.

use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Registro compartido de procesos en vuelo: clave de petición -> PID.
pub type Registry = Arc<Mutex<HashMap<String, u32>>>;

pub fn new_registry() -> Registry {
    Arc::new(Mutex::new(HashMap::new()))
}

/// Mata el proceso asociado a una petición cancelada.
pub fn cancel(reg: &Registry, key: &str) {
    let pid = reg.lock().ok().and_then(|mut m| m.remove(key));
    if let Some(pid) = pid {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

pub fn wa_ps1_path() -> Option<PathBuf> {
    let p = std::env::current_dir().unwrap_or_default().join("wa.ps1");
    if p.exists() { Some(p) } else { None }
}

pub fn browse_bin() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("BROWSE_BIN") {
        let pb = PathBuf::from(p);
        if pb.exists() { return Some(pb); }
    }
    let home = std::env::var("USERPROFILE").ok()?;
    let p = PathBuf::from(home).join(".local").join("bin").join("browse.exe");
    if p.exists() { Some(p) } else { None }
}

/// Ejecuta un comando, registra su PID bajo `key` y aplica timeout.
pub fn run(mut cmd: Command, timeout: Duration, key: &str, reg: &Registry) -> Result<String, String> {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("No se pudo iniciar el proceso: {e}"))?;
    let pid = child.id();
    if let Ok(mut m) = reg.lock() {
        m.insert(key.to_string(), pid);
    }
    let mut out_pipe = child.stdout.take();
    let mut err_pipe = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(r) = out_pipe.as_mut() {
            let _ = r.read_to_string(&mut s);
        }
        s
    });
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(r) = err_pipe.as_mut() {
            let _ = r.read_to_string(&mut s);
        }
        s
    });

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Ok(mut m) = reg.lock() { m.remove(key); }
                    return Err("Timeout: el proceso tardó demasiado.".to_string());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                if let Ok(mut m) = reg.lock() { m.remove(key); }
                return Err(format!("Error esperando el proceso: {e}"));
            }
        }
    };
    if let Ok(mut m) = reg.lock() { m.remove(key); }
    let out = out_thread.join().unwrap_or_default();
    let err = err_thread.join().unwrap_or_default();
    if status.success() {
        Ok(out)
    } else {
        let msg = if !err.trim().is_empty() { err } else { out };
        Err(msg.trim().to_string())
    }
}
