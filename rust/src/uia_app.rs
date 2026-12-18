//! uia_app - acceso nativo a UI Automation de WhatsApp, sin arrancar PowerShell.
//! Objetivo: sustituir las llamadas a wa.ps1 por COM directo (mucho más rápido).
//!
//! Operaciones portadas de `wa.ps1`: abrir chat (`Open-Chat`), leer mensajes
//! (`Get-ReadableMessages`) y enviar texto por el composer (`send`).
//! Los helpers de matching son puros y se prueban sin tocar la app real.

use std::time::{Duration, Instant};

use uiautomation::core::UIAutomation;
use uiautomation::inputs::Keyboard;
use uiautomation::patterns::{
    UIExpandCollapsePattern, UIInvokePattern, UILegacyIAccessiblePattern, UISelectionItemPattern,
    UIValuePattern,
};
use uiautomation::types::ControlType;
use uiautomation::UIElement;

/// Marca de error: el mensaje pudo haberse enviado ya (no reintentar por PowerShell).
pub const MAYBE_SENT_PREFIX: &str = "[pudo enviarse]";

/// Plazo para que el buscador asiente el filtro o aparezca el composer.
const WAIT_MS: u64 = 8000;

/// `WA_FORCE_PS=1`: no intentar UI Automation nativa, ir directo a PowerShell.
pub fn force_ps() -> bool {
    std::env::var("WA_FORCE_PS")
        .map(|v| {
            matches!(
                v.trim().to_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

pub struct WaApp {
    automation: UIAutomation,
}

impl WaApp {
    pub fn new() -> Result<Self, String> {
        let automation = UIAutomation::new().map_err(|e| e.to_string())?;
        Ok(WaApp { automation })
    }

    /// Ventana de WhatsApp (prefiere el contenido WebView2, titulado «…WhatsApp Business»).
    pub fn window(&self) -> Result<UIElement, String> {
        let wins = self
            .automation
            .create_matcher()
            .control_type(ControlType::Window)
            .contains_name("WhatsApp")
            .depth(2)
            .timeout(1500)
            .find_all()
            .map_err(|e| e.to_string())?;
        if wins.is_empty() {
            return Err("Ventana de WhatsApp no encontrada".to_string());
        }
        let best = wins
            .iter()
            .find(|w| name_of(w).contains("WhatsApp Business"))
            .unwrap_or(&wins[0]);
        Ok(best.clone())
    }

    /// Filas de chat visibles (DataItem).
    pub fn chat_rows(&self, win: &UIElement) -> Result<Vec<UIElement>, String> {
        self.automation
            .create_matcher()
            .from_ref(win)
            .control_type(ControlType::DataItem)
            .depth(20)
            .timeout(3000)
            .find_all()
            .map_err(|e| e.to_string())
    }

    /// Edits visibles de la ventana (buscador, composer…).
    pub fn edits(&self, win: &UIElement) -> Result<Vec<UIElement>, String> {
        self.automation
            .create_matcher()
            .from_ref(win)
            .control_type(ControlType::Edit)
            .depth(12)
            .timeout(2000)
            .find_all()
            .map_err(|e| e.to_string())
    }

    /// El Edit del buscador de chats (por nombre o por posición arriba a la izquierda).
    pub fn search_edit(&self, win: &UIElement) -> Result<UIElement, String> {
        let edits = self.edits(win)?;
        for e in &edits {
            let n = name_of(e).to_lowercase();
            if n.starts_with("search or start a new chat")
                || n.starts_with("buscar un chat o iniciar uno nuevo")
                || n.contains("buscar un chat")
            {
                return Ok(e.clone());
            }
        }
        // El buscador pierde el Name cuando ya tiene texto: cae al Edit de arriba a la izquierda.
        for e in &edits {
            if let Ok(r) = e.get_bounding_rectangle() {
                if r.get_left() < 400 && r.get_top() < 300 {
                    return Ok(e.clone());
                }
            }
        }
        Err("No se encontró el buscador de chats.".to_string())
    }

    /// El Edit de la caja de mensaje (por nombre o el Edit más bajo de la ventana).
    pub fn message_edit(&self, win: &UIElement) -> Result<UIElement, String> {
        let edits = self.edits(win)?;
        for e in &edits {
            let n = name_of(e).to_lowercase();
            if n.starts_with("type a message") || n.starts_with("escribir un mensaje") {
                return Ok(e.clone());
            }
        }
        let mut best: Option<(i32, UIElement)> = None;
        for e in &edits {
            if let Ok(r) = e.get_bounding_rectangle() {
                if best.as_ref().map(|(y, _)| r.get_top() > *y).unwrap_or(true) {
                    best = Some((r.get_top(), e.clone()));
                }
            }
        }
        best.map(|(_, e)| e)
            .ok_or_else(|| "No se encontró la caja de mensaje.".to_string())
    }

    /// Escribe en un Edit: primero ValuePattern y, si no queda, foco + teclas reales.
    /// Devuelve cómo se escribió (`value` o `keys`).
    pub fn set_text(&self, el: &UIElement, text: &str) -> Result<&'static str, String> {
        if let Ok(vp) = el.get_pattern::<UIValuePattern>() {
            if vp.set_value(text).is_ok() {
                std::thread::sleep(Duration::from_millis(120));
                if vp
                    .get_value()
                    .map(|v| v.trim() == text.trim())
                    .unwrap_or(false)
                {
                    return Ok("value");
                }
            }
        }
        el.set_focus().map_err(|e| e.to_string())?;
        let kb = Keyboard::new().interval(10);
        kb.send_keys("{ctrl}a").map_err(|e| e.to_string())?;
        kb.send_keys("{del}").map_err(|e| e.to_string())?;
        kb.send_text(text).map_err(|e| e.to_string())?;
        Ok("keys")
    }

    /// Pulsa teclas especiales en el elemento con foco (formato `{ctrl}a`, `{enter}`…).
    pub fn send_keys(&self, keys: &str) -> Result<(), String> {
        Keyboard::new()
            .interval(20)
            .send_keys(keys)
            .map_err(|e| e.to_string())
    }

    /// Escribe texto literal (sin interpretar llaves) en el elemento con foco.
    pub fn type_text(&self, text: &str) -> Result<(), String> {
        Keyboard::new()
            .interval(15)
            .send_text(text)
            .map_err(|e| e.to_string())
    }

    pub fn press_enter(&self) -> Result<(), String> {
        self.send_keys("{enter}")
    }

    /// Activa una fila de chat: Invoke, SelectionItem, ExpandCollapse, Legacy o clic.
    pub fn activate_row(&self, row: &UIElement) -> Result<&'static str, String> {
        if let Ok(p) = row.get_pattern::<UIInvokePattern>() {
            if p.invoke().is_ok() {
                return Ok("invoke");
            }
        }
        if let Ok(p) = row.get_pattern::<UISelectionItemPattern>() {
            if p.select().is_ok() {
                return Ok("select");
            }
        }
        if let Ok(p) = row.get_pattern::<UIExpandCollapsePattern>() {
            if p.expand().is_ok() {
                return Ok("expand");
            }
        }
        if let Ok(p) = row.get_pattern::<UILegacyIAccessiblePattern>() {
            if p.do_default_action().is_ok() {
                return Ok("legacy");
            }
        }
        row.click().map_err(|e| e.to_string())?;
        Ok("mouse")
    }

    /// Abre el chat del contacto con el buscador y devuelve el nombre de la caja de mensaje.
    /// Prueba el contacto tal cual y sin el `@` inicial.
    pub fn open_chat(&self, contact: &str) -> Result<String, String> {
        let contact = contact.trim();
        if contact.is_empty() {
            return Err("Falta el contacto para abrir el chat.".to_string());
        }
        let win = self.window()?;
        let mut last_err = String::new();
        for q in query_variants(contact) {
            match self.try_open_chat(&win, &q, contact) {
                Ok(name) => return Ok(name),
                Err(e) => {
                    last_err = e;
                    if let Ok(s) = self.search_edit(&win) {
                        let _ = self.set_text(&s, "");
                    }
                }
            }
        }
        Err(last_err)
    }

    fn try_open_chat(&self, win: &UIElement, query: &str, contact: &str) -> Result<String, String> {
        let search = self.search_edit(win)?;
        search.set_focus().map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_millis(150));
        self.set_text(&search, query)?;

        // El filtro se asentó cuando la PRIMERA fila de chat (con hora) es el contacto.
        let first = wait_until(WAIT_MS, 250, || {
            let rows = self.chat_rows(win).unwrap_or_default();
            let names: Vec<String> = rows.iter().map(name_of).collect();
            let first = first_chat_row_name(&names)?;
            if name_matches(&first, contact) {
                Some(first.to_string())
            } else {
                None
            }
        })
        .ok_or_else(|| format!("El buscador no mostró '{contact}' como primer resultado."))?;

        // Re-localiza la fila (la lista cambia mientras se filtra) y actívala.
        let rows = self.chat_rows(win)?;
        let target = rows
            .into_iter()
            .find(|r| {
                let n = name_of(r);
                has_time(&n) && name_matches(&n, contact)
            })
            .ok_or_else(|| format!("La fila '{first}' desapareció antes de poder abrirla."))?;
        let method = self.activate_row(&target)?;
        let mut edit = wait_until(WAIT_MS, 250, || self.message_edit(win).ok());
        if edit.is_none() && method != "mouse" {
            // El patrón no abrió el chat: un clic real suele resolverlo.
            let _ = target.click();
            edit = wait_until(WAIT_MS, 250, || self.message_edit(win).ok());
        }
        let edit = edit.ok_or_else(|| "No se abrió la caja de mensaje del chat.".to_string())?;
        std::thread::sleep(Duration::from_millis(300));
        let label = name_of(&edit);
        if compose_box_matches(&label, contact) == Some(false) {
            return Err(format!(
                "El chat abierto no parece ser '{contact}' (caja: '{label}')."
            ));
        }
        Ok(label)
    }

    /// Lee los últimos mensajes visibles del chat (Groups con hora en el panel derecho).
    pub fn read_chat(&self, contact: &str, last: usize) -> Result<String, String> {
        self.open_chat(contact)?;
        std::thread::sleep(Duration::from_millis(500));
        let win = self.window()?;
        let groups = self
            .automation
            .create_matcher()
            .from_ref(&win)
            .control_type(ControlType::Group)
            .depth(30)
            .timeout(3000)
            .find_all()
            .map_err(|e| e.to_string())?;
        let mut msgs: Vec<(i32, String)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for g in &groups {
            let name = name_of(g);
            if name.is_empty() || is_status_name(&name) {
                continue;
            }
            let rect = match g.get_bounding_rectangle() {
                Ok(r) => r,
                Err(_) => continue,
            };
            if rect.get_left() < 400 || rect.get_right() <= rect.get_left() {
                continue;
            }
            let n = collapse_ws(&name);
            // Mensajes llevan hora; los contenedores agrupan varios (>2 horas).
            if !has_time(&n) || time_count(&n) > 2 {
                continue;
            }
            if !seen.insert((n.clone(), rect.get_top())) {
                continue;
            }
            msgs.push((rect.get_top(), n));
        }
        msgs.sort_by_key(|(y, _)| *y);
        let take = last.max(1);
        let start = msgs.len().saturating_sub(take);
        let lines: Vec<String> = msgs[start..].iter().map(|(_, n)| n.clone()).collect();
        if lines.is_empty() {
            Ok("(sin mensajes visibles legibles)".to_string())
        } else {
            Ok(lines.join("\n"))
        }
    }

    /// Envía texto por la caja de mensaje. En `dry_run` escribe y borra sin enviar.
    pub fn send_text(&self, contact: &str, text: &str, dry_run: bool) -> Result<String, String> {
        if text.trim().is_empty() {
            return Err("Falta el texto a enviar.".to_string());
        }
        let box_name = self.open_chat(contact)?;
        let win = self.window()?;
        let edit = self.message_edit(&win)?;
        edit.set_focus().map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_millis(200));

        // El composer de WhatsApp no acepta ValuePattern: se escribe con teclas.
        // Si algo falla tras escribir, se limpia la caja antes de devolver el error.
        let typed = self
            .send_keys("{ctrl}a")
            .and_then(|_| self.send_keys("{del}"))
            .and_then(|_| self.type_text(text));
        if let Err(e) = typed {
            let _ = self.send_keys("{ctrl}a");
            let _ = self.send_keys("{del}");
            return Err(format!("No se pudo escribir en la caja: {e}"));
        }
        std::thread::sleep(Duration::from_millis(250));

        // Verificación best-effort: el ValuePattern del composer suele ser de solo lectura.
        if let Ok(vp) = edit.get_pattern::<UIValuePattern>() {
            if let Ok(v) = vp.get_value() {
                if !v.trim().is_empty() && !text_written(text, &v) {
                    let _ = self.send_keys("{ctrl}a");
                    let _ = self.send_keys("{del}");
                    return Err(format!(
                        "No se pudo verificar el texto en la caja (leído: '{}').",
                        crate::util::truncate(&v, 60)
                    ));
                }
            }
        }

        if dry_run {
            self.send_keys("{ctrl}a")?;
            self.send_keys("{del}")?;
            return Ok(format!(
                "DryRun: no enviado (texto borrado de la caja de '{box_name}')."
            ));
        }

        // A partir de aquí no se reintenta por otra vía: el mensaje pudo salir.
        self.press_enter()
            .map_err(|e| format!("{MAYBE_SENT_PREFIX} falló Enter tras escribir el texto: {e}"))?;
        std::thread::sleep(Duration::from_millis(800));
        Ok(format!("Mensaje enviado a {contact} (UIA)."))
    }
}

/// Nombre visible de un elemento (vacío si falla).
pub fn name_of(el: &UIElement) -> String {
    el.get_name().unwrap_or_default()
}

/// Normaliza un nombre para comparar: minúsculas, sin acentos ni espacios.
pub fn normalize_name(s: &str) -> String {
    crate::util::fold(s)
}

/// ¿El texto contiene el contacto esperado? Misma semántica que `Test-NameMatch`
/// de wa.ps1, incluida la comparación de teléfonos por dígitos y últimos 8.
pub fn name_matches(haystack: &str, needle: &str) -> bool {
    let h = normalize_name(haystack);
    let n = normalize_name(needle.trim_start_matches('@'));
    if h.is_empty() || n.is_empty() {
        return false;
    }
    if h.contains(&n) {
        return true;
    }
    if h.chars().count() >= 4 && n.contains(&h) {
        return true;
    }
    let dn: String = n.chars().filter(|c| c.is_ascii_digit()).collect();
    let dh: String = h.chars().filter(|c| c.is_ascii_digit()).collect();
    if dn.len() >= 6 && dh.contains(&dn) {
        return true;
    }
    // Teléfono escrito sin código de país: comparar los últimos 8 dígitos.
    if dn.len() >= 8 && dh.len() >= 8 && dh.ends_with(&dn[dn.len() - 8..]) {
        return true;
    }
    false
}

/// Cuenta las horas `HH:MM` de un texto (los contenedores juntan varias).
fn time_count(s: &str) -> usize {
    let chars: Vec<char> = s.chars().collect();
    let mut count = 0;
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ':' {
            let mut before = 0;
            let mut j = i;
            while j > 0 && chars[j - 1].is_ascii_digit() && before < 3 {
                j -= 1;
                before += 1;
            }
            let after_two = i + 2 < chars.len()
                && chars[i + 1].is_ascii_digit()
                && chars[i + 2].is_ascii_digit();
            if (1..=2).contains(&before) && after_two {
                count += 1;
            }
        }
        i += 1;
    }
    count
}

/// ¿El nombre lleva una hora visible? Las filas de chat y los mensajes la llevan.
pub fn has_time(s: &str) -> bool {
    time_count(s) > 0
}

/// ¿Es un chat fijado o un mensaje de sistema de fijado?
pub fn is_pinned_row(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    n.ends_with("pinned chat") || n.ends_with("se fijó el chat.") || n.ends_with("se fijo el chat.")
}

/// ¿Es el nombre de un estado de recibo (Delivered/Read/Sent/…)?
pub fn is_status_name(name: &str) -> bool {
    matches!(
        name.trim().to_lowercase().as_str(),
        "delivered" | "read" | "sent" | "seen" | "entregado" | "leído" | "leido" | "enviado"
    )
}

/// Primera fila de chat real: con hora y sin chats fijados ni mensajes de sistema.
pub fn first_chat_row_name(names: &[String]) -> Option<String> {
    names.iter().find_map(|n| {
        let n = n.trim();
        if n.is_empty() || is_pinned_row(n) || !has_time(n) {
            return None;
        }
        Some(n.to_string())
    })
}

/// Variantes de búsqueda de un contacto: tal cual y sin el `@` inicial.
pub fn query_variants(contact: &str) -> Vec<String> {
    let c = contact.trim();
    let mut out = vec![c.to_string()];
    if let Some(rest) = c.strip_prefix('@') {
        if !rest.is_empty() {
            out.push(rest.to_string());
        }
    }
    out
}

/// ¿La caja de mensaje nombra al contacto? `None` si solo tiene el placeholder.
pub fn compose_box_matches(label: &str, contact: &str) -> Option<bool> {
    let mut rest = label.trim();
    for p in ["Type a message", "Escribir un mensaje"] {
        if rest.to_lowercase().starts_with(&p.to_lowercase()) {
            rest = rest.get(p.len()..).unwrap_or("").trim();
            break;
        }
    }
    for p in ["to ", "a ", "para "] {
        if rest.to_lowercase().starts_with(p) {
            rest = rest.get(p.len()..).unwrap_or("").trim();
            break;
        }
    }
    if rest.is_empty() {
        None
    } else {
        Some(name_matches(rest, contact))
    }
}

/// ¿La caja contiene lo que se escribió? Compara normalizado (mejor esfuerzo):
/// contiene el texto completo o, si la lectura viene truncada, un prefijo largo.
pub fn text_written(expected: &str, got: &str) -> bool {
    let e = normalize_name(expected);
    let g = normalize_name(got);
    if e.is_empty() || g.is_empty() {
        return true; // solo emoji/símbolos o caja ilegible: no verificable, no bloquear
    }
    if g.contains(&e) {
        return true;
    }
    let probe: String = e.chars().take(30.min(g.chars().count())).collect();
    probe.chars().count() >= 4 && g.contains(&probe)
}

/// Colapsa espacios (los nombres de UIA traen saltos y dobles espacios).
pub fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Reintenta `f` hasta que devuelva algo o venza el plazo.
pub fn wait_until<T>(
    timeout_ms: u64,
    interval_ms: u64,
    mut f: impl FnMut() -> Option<T>,
) -> Option<T> {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        if let Some(v) = f() {
            return Some(v);
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(interval_ms.max(1)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_matches_acentos_mayusculas_y_telefonos() {
        assert!(name_matches("María José 4:15 PM", "maria jose"));
        assert!(name_matches("JOSÉ PÉREZ", "Jose Perez"));
        assert!(name_matches("Ana 300 111 2233 4:15 PM", "3001112233"));
        assert!(name_matches("Ana +57 300 111 2233", "3001112233"));
        // Teléfono sin código de país: coinciden los últimos 8 dígitos.
        assert!(name_matches("Telefono 57 301 555 6677", "3015556677"));
        assert!(!name_matches("Carlos 300 999 0000", "3001112233"));
        // Un nombre corto no debe coincidir por contención inversa.
        assert!(!name_matches("Ana", "Supermercado Ana Bolena"));
        assert!(!name_matches("", "ana"));
        assert!(!name_matches("ana", ""));
    }

    #[test]
    fn primera_fila_de_chat_ignora_no_horas_y_fijados() {
        let names = vec![
            "Pinned chat".to_string(),
            "Archived".to_string(),
            "Chat fijado Pinned chat".to_string(),
            "Ana 4:15 PM".to_string(),
            "Beto 10:05 a.m.".to_string(),
        ];
        assert_eq!(first_chat_row_name(&names).as_deref(), Some("Ana 4:15 PM"));
        assert_eq!(first_chat_row_name(&[]), None);
        assert_eq!(first_chat_row_name(&["sin hora".to_string()]), None);
        assert_eq!(first_chat_row_name(&["Se fijó el chat.".to_string()]), None);
    }

    #[test]
    fn variantes_de_busqueda_quitan_arroba() {
        assert_eq!(
            query_variants("@Ejemplo1011"),
            vec!["@Ejemplo1011", "Ejemplo1011"]
        );
        assert_eq!(query_variants("3001112233"), vec!["3001112233"]);
        assert_eq!(query_variants("  @  "), vec!["@"]);
        assert_eq!(query_variants("  Ana  "), vec!["Ana"]);
    }

    #[test]
    fn caja_de_mensaje_identifica_al_contacto() {
        assert_eq!(
            compose_box_matches("Type a message to María José", "maria jose"),
            Some(true)
        );
        assert_eq!(
            compose_box_matches("Escribir un mensaje a 300 111 2233", "3001112233"),
            Some(true)
        );
        assert_eq!(compose_box_matches("Escribir un mensaje", "María"), None);
        assert_eq!(
            compose_box_matches("Type a message to Otra Persona", "María José"),
            Some(false)
        );
    }

    #[test]
    fn detecta_hora_en_filas_y_mensajes() {
        assert!(has_time("Ana 4:15 PM"));
        assert!(has_time("Beto 10:05 a.m."));
        assert!(has_time("12:30"));
        assert!(!has_time("Ana"));
        assert!(!has_time("Ana 4:5 PM"));
        assert_eq!(time_count("Ana 4:15 PM · 5:20"), 2);
        assert_eq!(time_count("contenedor 4:15 5:20 6:30"), 3);
        assert!(is_pinned_row("Algo Pinned chat"));
        assert!(is_pinned_row("Se fijó el chat."));
        assert!(!is_pinned_row("Ana 4:15 PM"));
        assert!(is_status_name("Entregado"));
        assert!(is_status_name("READ"));
        assert!(!is_status_name("Ana 4:15 PM hola"));
    }

    #[test]
    fn wait_until_reintenta_hasta_el_limite() {
        let mut n = 0;
        let got = wait_until(500, 5, || {
            n += 1;
            if n >= 3 {
                Some(n)
            } else {
                None
            }
        });
        assert_eq!(got, Some(3));
        let none: Option<()> = wait_until(30, 5, || None);
        assert_eq!(none, None);
    }

    #[test]
    fn verificacion_del_texto_escrito() {
        assert!(text_written("Hola, ¿qué tal?", "Hola, ¿qué tal?"));
        assert!(text_written("Hola", "Hola mundo"));
        assert!(text_written(
            "Un mensaje bastante largo que supera los treinta caracteres",
            "Un mensaje bastante largo que"
        ));
        assert!(!text_written("Hola", "Adiós"));
        assert!(text_written("😀", "😀")); // solo emoji: no verificable → no bloquea
        assert!(text_written("Hola", "")); // caja ilegible: no bloquear
    }
}
