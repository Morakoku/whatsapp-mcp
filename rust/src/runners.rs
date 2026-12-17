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

/// Aviso cuando un comando consume más del 80% del timeout configurado (#74).
pub fn slow_warning(elapsed: Duration, timeout: Duration) -> Option<String> {
    if timeout.is_zero() {
        return None;
    }
    if elapsed.as_secs_f64() > timeout.as_secs_f64() * 0.8 {
        Some(format!(
            "\n[aviso] El comando tardó {:.1}s de un timeout de {:.1}s (>{:.0}%). Si es normal, sube los timeouts en wa-config.json.",
            elapsed.as_secs_f64(),
            timeout.as_secs_f64(),
            80.0
        ))
    } else {
        None
    }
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
pub fn run(cmd: Command, timeout: Duration, key: &str, reg: &Registry) -> Result<String, String> {
    run_with_input(cmd, timeout, key, reg, None)
}

/// Como [`run`], pero puede alimentar `input` por stdin (scripts largos del
/// navegador que no caben en la línea de comandos: `browse execute --file -`).
pub fn run_with_input(
    mut cmd: Command,
    timeout: Duration,
    key: &str,
    reg: &Registry,
    input: Option<&str>,
) -> Result<String, String> {
    if input.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("No se pudo iniciar el proceso: {e}"))?;
    let pid = child.id();
    if let Ok(mut m) = reg.lock() {
        m.insert(key.to_string(), pid);
    }

    // El stdin se escribe en otro hilo: si el hijo no consume, no bloquea el timeout.
    if let Some(data) = input {
        if let Some(mut si) = child.stdin.take() {
            let data = data.to_string();
            std::thread::spawn(move || {
                use std::io::Write;
                let _ = si.write_all(data.as_bytes());
            });
        }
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
        if let Some(warning) = slow_warning(start.elapsed(), timeout) {
            out.push_str(&warning);
        }
        Ok(out)
    } else {
        let msg = if !err.trim().is_empty() { err } else { out };
        Err(msg.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aviso_solo_pasado_el_80_por_ciento() {
        let timeout = Duration::from_millis(1000);
        assert!(slow_warning(Duration::from_millis(500), timeout).is_none());
        assert!(slow_warning(Duration::from_millis(800), timeout).is_none());
        let aviso = slow_warning(Duration::from_millis(850), timeout).expect("debe avisar");
        assert!(aviso.contains("80"));
        assert!(aviso.contains("timeout"));
        assert!(slow_warning(Duration::from_millis(10), Duration::ZERO).is_none());
    }

    #[test]
    fn stdin_se_escribe_al_proceso() {
        let reg = new_registry();
        let mut cmd = Command::new("cmd");
        cmd.args(["/c", "findstr", "hola"]);
        let out = run_with_input(
            cmd,
            Duration::from_secs(20),
            "req-stdin",
            &reg,
            Some("hola mundo\nadios\n"),
        )
        .expect("findstr debe terminar bien");
        assert!(out.contains("hola mundo"), "salida: {out}");
        assert!(!out.contains("adios"), "solo pasa la línea que coincide");
        assert!(reg.lock().unwrap().is_empty());
    }

    #[test]
    fn cancelacion_mata_el_proceso_y_limpia_el_registro() {
        let reg = new_registry();
        let reg_child = reg.clone();
        let start = Instant::now();
        let handle = std::thread::spawn(move || {
            let mut cmd = Command::new("cmd");
            cmd.args(["/c", "ping", "-n", "10", "127.0.0.1"]);
            run(cmd, Duration::from_secs(30), "req-cancel", &reg_child)
        });
        std::thread::sleep(Duration::from_millis(400));
        assert!(
            reg.lock().unwrap().contains_key("req-cancel"),
            "el PID debe estar registrado mientras corre"
        );
        cancel(&reg, "req-cancel");
        let result = handle.join().expect("el hilo no debe entrar en pánico");
        assert!(result.is_err(), "el proceso cancelado termina con error");
        assert!(
            reg.lock().unwrap().is_empty(),
            "no debe quedar ningún PID registrado"
        );
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "la cancelación debe cortar el proceso lento"
        );
    }
}
