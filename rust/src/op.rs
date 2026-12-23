//! op - plazo y cancelación de una operación de UI Automation.
//!
//! La automatización corre dentro del propio servidor: no hay un proceso que matar. Cada
//! espera y cada paso irreversible consultan aquí si deben seguir. Lo único que no se
//! puede interrumpir es una llamada a Windows que no vuelva.

use std::cell::RefCell;
use std::time::{Duration, Instant};

struct Op {
    deadline: Instant,
    is_cancelled: Box<dyn Fn() -> bool>,
}

thread_local! {
    static CURRENT: RefCell<Option<Op>> = const { RefCell::new(None) };
}

const TIMEOUT: &str = "Timeout: WhatsApp no terminó a tiempo; no se llegó a completar la acción.";
const CANCELLED: &str = "Petición cancelada antes de completar la acción.";

/// `Err` si la operación en curso se canceló o agotó su plazo.
pub fn check() -> Result<(), String> {
    CURRENT.with(|c| match &*c.borrow() {
        Some(op) if (op.is_cancelled)() => Err(CANCELLED.to_string()),
        Some(op) if Instant::now() >= op.deadline => Err(TIMEOUT.to_string()),
        _ => Ok(()),
    })
}

/// ¿El error es de plazo o cancelación? Entonces no se prueba por otra vía, y se sabe que
/// la acción no llegó a hacerse: los pasos irreversibles comprueban antes.
pub fn stopped(error: &str) -> bool {
    error.contains(TIMEOUT) || error.contains(CANCELLED)
}

/// Ejecuta `f` con plazo. Si falló por agotarlo, el error lo dice en lugar de "no se
/// encontró…"; un aviso de que el mensaje pudo salir se conserva siempre.
pub fn run<T>(
    timeout: Duration,
    is_cancelled: Box<dyn Fn() -> bool>,
    f: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            CURRENT.with(|c| *c.borrow_mut() = None);
        }
    }
    let op = Op {
        deadline: Instant::now() + timeout,
        is_cancelled,
    };
    CURRENT.with(|c| *c.borrow_mut() = Some(op));
    let _clear = Clear;
    let out = f();
    match (out, check()) {
        (Err(e), Err(stop)) if !e.contains(crate::uia_app::MAYBE_SENT_PREFIX) => Err(stop),
        (out, _) => out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plazo_y_cancelacion_cortan_las_esperas() {
        let no = || Box::new(|| false) as Box<dyn Fn() -> bool>;
        let start = Instant::now();
        let out: Result<(), String> = run(Duration::from_millis(50), no(), || {
            crate::uia_app::wait_until(60_000, 5, || None::<()>).ok_or("no aparece".into())
        });
        assert!(stopped(&out.unwrap_err()) && start.elapsed() < Duration::from_secs(5));
        let out: Result<(), String> = run(Duration::from_secs(60), Box::new(|| true), check);
        assert!(stopped(&out.unwrap_err()));
        // Lo que pudo salir se sigue diciendo, y fuera de una operación no hay plazo.
        let doubt: Result<(), String> = run(Duration::ZERO, no(), || {
            Err(format!("{} x", crate::uia_app::MAYBE_SENT_PREFIX))
        });
        assert!(!stopped(&doubt.unwrap_err()));
        assert!(check().is_ok());
        assert_eq!(run(Duration::from_secs(60), no(), || Ok(1)), Ok(1));
    }
}
