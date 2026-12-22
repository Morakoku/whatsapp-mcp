//! uia_app - acceso nativo a UI Automation de WhatsApp, sin arrancar PowerShell.
//! Objetivo: sustituir las llamadas a wa.ps1 por COM directo (mucho más rápido).
//!
//! Operaciones portadas de `wa.ps1`: abrir chat (`Open-Chat`), leer mensajes
//! (`Get-ReadableMessages`), enviar texto por el composer (`send`), listar y
//! buscar chats (`chats`/`search`), estado de la ventana (`status`/`openapp`)
//! y descargar media (`downloadmedia`).
//! Los helpers de matching son puros y se prueban sin tocar la app real.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use uiautomation::core::UIAutomation;
use uiautomation::inputs::Keyboard;
use uiautomation::patterns::{
    UIExpandCollapsePattern, UIInvokePattern, UILegacyIAccessiblePattern, UIScrollPattern,
    UISelectionItemPattern, UIValuePattern,
};
use uiautomation::types::{ControlType, ScrollAmount};
use uiautomation::UIElement;

/// Marca de error: el mensaje pudo haberse enviado ya (no reintentar por PowerShell).
pub const MAYBE_SENT_PREFIX: &str = "[pudo enviarse]";

/// Plazo para que el buscador asiente el filtro o aparezca el composer.
const WAIT_MS: u64 = 8000;

/// Corte horizontal entre la lista de chats/paneles (izquierda) y el chat (derecha).
const CHAT_AREA_X: i32 = 350;

/// Alto aproximado de la cabecera del chat, relativo al borde superior de la ventana.
const HEADER_HEIGHT: i32 = 160;

/// Etiquetas del menú (⋮) de la cabecera del chat, en inglés y español.
const CHAT_MENU_LABELS: &[&str] = &["Menu", "Menú", "More options", "Más opciones"];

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

    /// Todos los descendientes de un tipo de control (lista vacía si no hay).
    fn elements_of(
        &self,
        root: &UIElement,
        ct: ControlType,
        depth: u32,
        timeout: u64,
    ) -> Vec<UIElement> {
        self.automation
            .create_matcher()
            .from_ref(root)
            .control_type(ct)
            .depth(depth)
            .timeout(timeout)
            .find_all()
            .unwrap_or_default()
    }

    /// Todos los descendientes de la ventana (sin filtrar por tipo), como hace
    /// wa.ps1 con TrueCondition. Cuesta más que [`Self::elements_of`]: úsalo
    /// solo cuando de verdad se necesita recorrer todo el árbol.
    fn all_descendants(&self, root: &UIElement, depth: u32, timeout: u64) -> Vec<UIElement> {
        self.automation
            .create_matcher()
            .from_ref(root)
            .depth(depth)
            .timeout(timeout)
            .find_all()
            .unwrap_or_default()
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

    /// Escribe solo con teclas reales (foco + Ctrl+A + Supr + texto), sin
    /// ValuePattern. Imprescindible en el buscador de chats: `SetValue` deja el
    /// valor "puesto" al leerlo de vuelta, pero WhatsApp no filtra la lista sin
    /// eventos de teclado (el texto se veía en la caja y nada se movía).
    pub fn set_text_keys(&self, el: &UIElement, text: &str) -> Result<(), String> {
        el.set_focus().map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_millis(120));
        let kb = Keyboard::new().interval(10);
        kb.send_keys("{ctrl}a").map_err(|e| e.to_string())?;
        kb.send_keys("{del}").map_err(|e| e.to_string())?;
        if !text.is_empty() {
            kb.send_text(text).map_err(|e| e.to_string())?;
        }
        Ok(())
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

    /// Activa un elemento: Invoke, SelectionItem, ExpandCollapse, Legacy o clic.
    pub fn activate_element(&self, el: &UIElement) -> Result<&'static str, String> {
        if let Ok(p) = el.get_pattern::<UIInvokePattern>() {
            if p.invoke().is_ok() {
                return Ok("invoke");
            }
        }
        if let Ok(p) = el.get_pattern::<UISelectionItemPattern>() {
            if p.select().is_ok() {
                return Ok("select");
            }
        }
        if let Ok(p) = el.get_pattern::<UIExpandCollapsePattern>() {
            if p.expand().is_ok() {
                return Ok("expand");
            }
        }
        if let Ok(p) = el.get_pattern::<UILegacyIAccessiblePattern>() {
            if p.do_default_action().is_ok() {
                return Ok("legacy");
            }
        }
        el.click().map_err(|e| e.to_string())?;
        Ok("mouse")
    }

    /// Activa una fila de chat (compatibilidad: misma lógica que [`Self::activate_element`]).
    pub fn activate_row(&self, row: &UIElement) -> Result<&'static str, String> {
        self.activate_element(row)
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
                        let _ = self.set_text_keys(&s, "");
                    }
                }
            }
        }
        Err(last_err)
    }

    fn try_open_chat(&self, win: &UIElement, query: &str, contact: &str) -> Result<String, String> {
        let search = self.search_edit(win)?;
        // Tecleo real: con ValuePattern el buscador no filtra (ver set_text_keys).
        self.set_text_keys(&search, query)?;
        std::thread::sleep(Duration::from_millis(150));

        // Espera a ver la misma fila, con el nombre exacto, en 3 sondeos seguidos.
        let mut problem = String::new();
        let mut last = String::new();
        let mut repeats = 0;
        let target = wait_until(WAIT_MS, 250, || {
            let rows = self.chat_rows(win).unwrap_or_default();
            let names: Vec<String> = rows.iter().map(name_of).collect();
            match pick_chat_row(&names, contact) {
                Ok(i) => {
                    repeats = if names[i] == last { repeats + 1 } else { 0 };
                    last = names[i].clone();
                    (repeats >= 2).then(|| rows[i].clone())
                }
                Err(e) => {
                    problem = e;
                    repeats = 0;
                    last.clear();
                    None
                }
            }
        })
        .ok_or_else(|| {
            if problem.is_empty() {
                format!("La lista de chats no se estabilizó al buscar '{contact}'.")
            } else {
                problem.clone()
            }
        })?;
        let method = self.activate_row(&target)?;
        let mut opened = self.wait_chat_open(win, contact);
        if opened.is_err() && method != "mouse" && chat_row_is(&name_of(&target), contact) {
            // El patrón no abrió el chat: un clic real suele resolverlo.
            let _ = target.click();
            opened = self.wait_chat_open(win, contact);
        }
        opened
    }

    /// Espera a que el chat abierto sea el de `contact` y devuelve el nombre de la caja
    /// de mensaje. Hace falta una prueba positiva (la caja o la cabecera lo nombran):
    /// justo tras el clic, la caja visible puede ser todavía la del chat anterior.
    fn wait_chat_open(&self, win: &UIElement, contact: &str) -> Result<String, String> {
        let mut label = None;
        let opened = wait_until(WAIT_MS, 250, || {
            let name = name_of(&self.message_edit(win).ok()?);
            let ok = compose_box_matches(&name, contact) == Some(true)
                || self.header_names_contact(win, contact);
            label = Some(name.clone());
            ok.then_some(name)
        });
        opened.ok_or_else(|| match label {
            None => "No se abrió la caja de mensaje del chat.".to_string(),
            Some(l) => format!("El chat abierto no parece ser '{contact}' (caja: '{l}')."),
        })
    }

    /// ¿Algún texto de la cabecera del chat es exactamente el contacto?
    fn header_names_contact(&self, win: &UIElement, contact: &str) -> bool {
        let bottom = header_bottom(win);
        [ControlType::Text, ControlType::Button, ControlType::Group]
            .into_iter()
            .flat_map(|ct| self.elements_of(win, ct, 25, 250))
            .any(|e| {
                e.get_bounding_rectangle()
                    .map(|r| {
                        r.get_width() > 0 && r.get_left() >= CHAT_AREA_X && r.get_bottom() <= bottom
                    })
                    .unwrap_or(false)
                    && same_recipient(&name_of(&e), contact)
            })
    }

    /// Grupos de mensaje visibles en el panel derecho (burbujas y estados de recibo),
    /// ordenados de arriba a abajo.
    fn message_groups(&self, win: &UIElement) -> Vec<MsgGroup> {
        let groups = self.elements_of(win, ControlType::Group, 30, 3000);
        let mut out: Vec<MsgGroup> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for g in groups {
            let name = name_of(&g);
            if name.is_empty() {
                continue;
            }
            let Ok(rect) = g.get_bounding_rectangle() else {
                continue;
            };
            if rect.get_left() < CHAT_AREA_X || rect.get_right() <= rect.get_left() {
                continue;
            }
            let n = collapse_ws(&name);
            // Los mensajes llevan hora; los contenedores agrupan varias (>2 horas).
            if !is_status_name(&n) && (!has_time(&n) || time_count(&n) > 2) {
                continue;
            }
            if !seen.insert((n.clone(), rect.get_top())) {
                continue;
            }
            out.push(MsgGroup {
                name: n,
                y: rect.get_top(),
                el: g,
            });
        }
        out.sort_by_key(|g| g.y);
        out
    }

    /// Último mensaje real del chat (sin contar los estados de recibo).
    fn last_message_group(&self, win: &UIElement) -> Result<MsgGroup, String> {
        self.message_groups(win)
            .into_iter()
            .rev()
            .find(|g| !is_status_name(&g.name))
            .ok_or_else(|| "No se encontraron mensajes en el chat.".to_string())
    }

    /// Desplaza la conversación hacia arriba `pages` páginas.
    /// Primero ScrollPattern del mayor elemento desplazable del chat y, si no
    /// hay, PageUp con el foco en la caja de mensaje (igual que wa.ps1).
    fn scroll_chat_up(&self, win: &UIElement, pages: usize) -> Result<&'static str, String> {
        if pages == 0 {
            return Ok("none");
        }
        let mut best: Option<(i64, UIScrollPattern)> = None;
        for e in self.all_descendants(win, 30, 3000) {
            let Ok(sp) = e.get_pattern::<UIScrollPattern>() else {
                continue;
            };
            if !sp.is_vertically_scrollable().unwrap_or(false) {
                continue;
            }
            let Ok(r) = e.get_bounding_rectangle() else {
                continue;
            };
            if r.get_width() <= 0 || r.get_left() < CHAT_AREA_X {
                continue;
            }
            let area = r.get_width() as i64 * r.get_height() as i64;
            if best.as_ref().map(|(a, _)| area > *a).unwrap_or(true) {
                best = Some((area, sp));
            }
        }
        if let Some((_, sp)) = best {
            for _ in 0..pages {
                if sp
                    .scroll(ScrollAmount::NoAmount, ScrollAmount::LargeDecrement)
                    .is_err()
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(450));
            }
            return Ok("scroll");
        }
        // Respaldo: PageUp con el foco en la caja de mensaje.
        let edit = self.message_edit(win)?;
        edit.set_focus().map_err(|e| e.to_string())?;
        for _ in 0..pages {
            self.send_keys("{pgup}")?;
        }
        Ok("pageup")
    }

    /// Lee los últimos mensajes visibles del chat (Groups con hora en el panel derecho).
    /// Con `scroll > 0` sube antes esa cantidad de páginas para leer mensajes anteriores.
    pub fn read_chat(&self, contact: &str, last: usize, scroll: usize) -> Result<String, String> {
        self.open_chat(contact)?;
        if scroll > 0 {
            let win = self.window()?;
            self.scroll_chat_up(&win, scroll)?;
        }
        std::thread::sleep(Duration::from_millis(500));
        let win = self.window()?;
        let msgs: Vec<String> = self
            .message_groups(&win)
            .into_iter()
            .filter(|g| !is_status_name(&g.name))
            .map(|g| g.name)
            .collect();
        let take = last.max(1);
        let start = msgs.len().saturating_sub(take);
        let lines: Vec<String> = msgs[start..].to_vec();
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

    // --- Operaciones de chat portadas de wa.ps1 ---

    /// Botón de la cabecera del chat por etiqueta (Menu, Search…).
    fn header_button(&self, win: &UIElement, labels: &[&str]) -> Option<UIElement> {
        let bottom = header_bottom(win);
        self.elements_of(win, ControlType::Button, 25, 400)
            .into_iter()
            .find(|b| {
                let Ok(r) = b.get_bounding_rectangle() else {
                    return false;
                };
                r.get_width() > 0
                    && r.get_left() >= CHAT_AREA_X
                    && r.get_top() <= bottom
                    && label_matches(&name_of(b), labels)
            })
    }

    /// El bloque más ancho de la cabecera que no es un botón genérico (contacto/grupo).
    fn header_main_element(&self, win: &UIElement) -> Option<UIElement> {
        let bottom = header_bottom(win);
        let mut best: Option<(i32, UIElement)> = None;
        for ct in [
            ControlType::Button,
            ControlType::Group,
            ControlType::Pane,
            ControlType::Text,
        ] {
            for e in self.elements_of(win, ct, 25, 300) {
                let Ok(r) = e.get_bounding_rectangle() else {
                    continue;
                };
                if r.get_width() <= 0 || r.get_left() < CHAT_AREA_X || r.get_top() > bottom {
                    continue;
                }
                let n = name_of(&e);
                if n.is_empty() || generic_header_name(&n) {
                    continue;
                }
                if best
                    .as_ref()
                    .map(|(w, _)| r.get_width() > *w)
                    .unwrap_or(true)
                {
                    best = Some((r.get_width(), e));
                }
            }
        }
        best.map(|(_, e)| e)
    }

    /// Menú contextual abierto del mensaje (Menu o el primer MenuItem).
    fn context_menu(&self, win: &UIElement) -> Option<UIElement> {
        for m in self.elements_of(win, ControlType::Menu, 25, 300) {
            if label_matches(
                &name_of(&m),
                &["Menu", "Menú", "Context menu", "Menú contextual"],
            ) {
                return Some(m);
            }
        }
        self.elements_of(win, ControlType::MenuItem, 25, 300)
            .into_iter()
            .next()
    }

    /// Opción del menú contextual por etiqueta.
    fn menu_item(&self, win: &UIElement, labels: &[&str]) -> Option<UIElement> {
        self.elements_of(win, ControlType::MenuItem, 25, 300)
            .into_iter()
            .find(|e| label_matches(&name_of(e), labels))
    }

    /// Pulsa una opción del menú contextual (espera a que aparezca).
    fn click_menu_item(&self, win: &UIElement, labels: &[&str]) -> Result<(), String> {
        let item = wait_until(3000, 200, || self.menu_item(win, labels))
            .ok_or_else(|| format!("No se encontró la opción del menú: {}", labels.join(" / ")))?;
        self.activate_element(&item).map(|_| ())
    }

    /// Abre el menú del último mensaje: clic derecho en la burbuja o botón de opciones.
    fn open_last_message_menu(&self, win: &UIElement) -> Result<(), String> {
        let g = self.last_message_group(win)?;
        let _ = g.el.right_click();
        std::thread::sleep(Duration::from_millis(500));
        if self.context_menu(win).is_some() {
            return Ok(());
        }
        let btn = self
            .elements_of(&g.el, ControlType::Button, 8, 300)
            .into_iter()
            .find(|b| {
                label_matches(
                    &name_of(b),
                    &[
                        "Menu",
                        "Menú",
                        "Message options",
                        "Opciones del mensaje",
                        "More options",
                        "Más opciones",
                    ],
                )
            });
        if let Some(btn) = btn {
            let _ = self.activate_element(&btn);
            if wait_until(2500, 200, || self.context_menu(win)).is_some() {
                return Ok(());
            }
        }
        Err("No se pudo abrir el menú del último mensaje.".to_string())
    }

    /// ¿Algún descendiente del participante dice admin/administrador?
    fn has_admin_child(&self, row: &UIElement) -> bool {
        self.elements_of(row, ControlType::Text, 6, 0)
            .iter()
            .any(|t| {
                let n = name_of(t).to_lowercase();
                n.contains("admin") || n.contains("administrador")
            })
    }

    /// Abre el chat y lo marca como leído (menú del header → Mark as read).
    pub fn mark_read(&self, contact: &str) -> Result<String, String> {
        self.open_chat(contact)?;
        let win = self.window()?;
        let Some(menu) = self.header_button(&win, CHAT_MENU_LABELS) else {
            return Ok(format!(
                "No se encontró el menú del header; abrir el chat ya lo marca como leído: {contact}"
            ));
        };
        self.activate_element(&menu)?;
        std::thread::sleep(Duration::from_millis(400));
        if let Some(item) = wait_until(2500, 200, || {
            self.menu_item(&win, &["Mark as read", "Marcar como leído"])
        }) {
            self.activate_element(&item)?;
            return Ok(format!("Chat marcado como leído: {contact} (UIA)."));
        }
        let unread = self.menu_item(&win, &["Mark as unread", "Marcar como no leído"]);
        let _ = self.send_keys("{esc}");
        Ok(if unread.is_some() {
            format!("El chat {contact} ya estaba marcado como leído.")
        } else {
            format!(
                "No se encontró la opción en el menú; abrir el chat ya lo marca como leído: {contact}"
            )
        })
    }

    /// Nombres crudos de las filas de chat visibles (DataItem).
    fn chat_row_names(&self, win: &UIElement) -> Vec<String> {
        self.chat_rows(win)
            .unwrap_or_default()
            .iter()
            .map(name_of)
            .collect()
    }

    /// Chats visibles paginados (`limit`/`offset`), con nombre y hora.
    pub fn list_chats(&self, limit: usize, offset: usize) -> Result<String, String> {
        let win = self.window()?;
        let labels = chat_row_labels(&self.chat_row_names(&win));
        if labels.is_empty() {
            return Err("No se encontraron chats visibles en la lista.".to_string());
        }
        Ok(page_labels(&labels, limit, offset).join("\n"))
    }

    /// Busca en el buscador de chats, lista las filas filtradas y limpia el buscador.
    pub fn search_chats(&self, query: &str) -> Result<String, String> {
        let win = self.window()?;
        let el = self.search_edit(&win)?;
        el.set_focus().map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_millis(150));
        let mut search = UiaSearchBox { app: self, el };
        let rows = run_search(&mut search, query, || self.chat_row_names(&win))?;
        if rows.is_empty() {
            return Ok("(sin resultados)".to_string());
        }
        Ok(rows.join("\n"))
    }

    /// Estado de la ventana sin PowerShell: ventana, proceso, pid y rectángulo.
    pub fn status(&self) -> Result<String, String> {
        let win = self.window()?;
        let pid = win.get_process_id().map_err(|e| e.to_string())?;
        let process = process_name(pid).unwrap_or_default();
        let rect = win
            .get_bounding_rectangle()
            .map(|r| {
                format!(
                    "{},{},{},{}",
                    r.get_left(),
                    r.get_top(),
                    r.get_width(),
                    r.get_height()
                )
            })
            .unwrap_or_default();
        let v = serde_json::json!({
            "ok": true,
            "window": name_of(&win),
            "process": process,
            "pid": pid,
            "rect": rect,
        });
        Ok(v.to_string())
    }

    /// Abre WhatsApp si no está abierto (Store o Win32) y confirma que hay ventana.
    pub fn open_app(&self) -> Result<String, String> {
        if self.window().is_ok() {
            return Ok("WhatsApp abierto.".to_string());
        }
        // Misma vía que wa.ps1 para la app de la Store, sin PowerShell.
        let _ = std::process::Command::new("explorer.exe")
            .arg("shell:AppsFolder\\5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App")
            .spawn();
        if wait_until(12_000, 500, || self.window().ok()).is_some() {
            return Ok("WhatsApp abierto.".to_string());
        }
        for exe in wa_exe_candidates() {
            if !std::path::Path::new(&exe).exists() {
                continue;
            }
            let _ = std::process::Command::new(&exe).spawn();
            if wait_until(12_000, 500, || self.window().ok()).is_some() {
                return Ok("WhatsApp abierto.".to_string());
            }
        }
        Err("No se pudo abrir la app de WhatsApp.".to_string())
    }

    /// Descarga la media del último mensaje descargable del chat: botón
    /// Download/Descargar de la burbuja o visor de la imagen (igual que wa.ps1).
    pub fn download_media(&self, contact: &str) -> Result<String, String> {
        self.open_chat(contact)?;
        let win = self.window()?;
        let groups = self.message_groups(&win);
        if groups.is_empty() {
            return Err("No se encontraron mensajes en el chat.".to_string());
        }
        for g in groups.iter().rev() {
            let dl = self
                .elements_of(&g.el, ControlType::Button, 8, 250)
                .into_iter()
                .find(|b| label_matches(&name_of(b), &["Download", "Descargar"]));
            if let Some(btn) = dl {
                self.activate_element(&btn)?;
                return Ok(format!("Descargando media: {} (UIA).", g.name));
            }
            if !is_media_name(&g.name) {
                continue;
            }
            let img = self
                .elements_of(&g.el, ControlType::Image, 8, 250)
                .into_iter()
                .next();
            let Some(img) = img else {
                continue;
            };
            self.activate_element(&img)?;
            std::thread::sleep(Duration::from_millis(900));
            let viewer_dl = wait_until(4000, 200, || {
                self.elements_of(&win, ControlType::Button, 25, 250)
                    .into_iter()
                    .find(|b| label_matches(&name_of(b), &["Download", "Descargar"]))
            });
            let res = match &viewer_dl {
                Some(btn) => self.activate_element(btn).map(|_| ()),
                None => Err("No apareció el botón de descarga del visor.".to_string()),
            };
            // Cierra el visor pase lo que pase.
            let _ = self.send_keys("{esc}");
            std::thread::sleep(Duration::from_millis(400));
            if res.is_ok() {
                return Ok(format!("Descargando media: {} (UIA).", g.name));
            }
        }
        Err("No se encontró un adjunto descargable en los últimos mensajes.".to_string())
    }

    /// Abre la info del grupo y lista participantes (admin marcado con [admin]).
    pub fn group_info(&self, contact: &str) -> Result<String, String> {
        self.open_chat(contact)?;
        let win = self.window()?;
        let hdr = self
            .header_main_element(&win)
            .ok_or("No se encontró el encabezado del chat para abrir la info.")?;
        self.activate_element(&hdr)?;
        let rows = wait_until(WAIT_MS, 250, || {
            let mut list: Vec<(String, i32, bool)> = Vec::new();
            for ct in [ControlType::ListItem, ControlType::DataItem] {
                for e in self.elements_of(&win, ct, 30, 250) {
                    let Ok(r) = e.get_bounding_rectangle() else {
                        continue;
                    };
                    let n = collapse_ws(&name_of(&e));
                    if n.is_empty() || r.get_width() <= 0 || r.get_left() < CHAT_AREA_X {
                        continue;
                    }
                    let child_admin = self.has_admin_child(&e);
                    list.push((n, r.get_top(), child_admin));
                }
            }
            if list.is_empty() {
                None
            } else {
                Some(list)
            }
        });
        // El contador "N participantes" marca dónde empieza la lista real.
        let mut min_y = 0;
        let mut found_min = false;
        for ct in [
            ControlType::ListItem,
            ControlType::DataItem,
            ControlType::Text,
        ] {
            if found_min {
                break;
            }
            for e in self.elements_of(&win, ct, 30, 250) {
                let n = collapse_ws(&name_of(&e));
                if is_participants_count(&n) {
                    if let Ok(r) = e.get_bounding_rectangle() {
                        min_y = r.get_top();
                        found_min = true;
                        break;
                    }
                }
            }
        }
        // Cerrar el panel de info (Close/Cerrar dentro del panel o Esc).
        let close = self
            .elements_of(&win, ControlType::Button, 30, 250)
            .into_iter()
            .find(|b| {
                let n = name_of(b);
                (n == "Close" || n == "Cerrar")
                    && b.get_bounding_rectangle()
                        .map(|r| r.get_width() > 0 && r.get_left() >= CHAT_AREA_X)
                        .unwrap_or(false)
            });
        match close {
            Some(b) => {
                let _ = self.activate_element(&b);
            }
            None => {
                let _ = self.send_keys("{esc}");
            }
        }
        let Some(rows) = rows else {
            return Err(
                "No se encontró la lista de participantes (¿es un grupo? ¿se abrió el panel?)."
                    .to_string(),
            );
        };
        let lines = group_participant_lines(&rows, min_y);
        if lines.is_empty() {
            Ok("(sin participantes legibles; prueba wa.ps1 dump -To \"<grupo>\")".to_string())
        } else {
            Ok(lines.join("\n"))
        }
    }

    /// Busca un texto dentro del chat abierto y devuelve las coincidencias visibles.
    pub fn search_in_chat(
        &self,
        contact: &str,
        query: &str,
        limit: usize,
    ) -> Result<String, String> {
        let query = query.trim();
        if query.is_empty() {
            return Err("Falta el texto a buscar dentro del chat.".to_string());
        }
        self.open_chat(contact)?;
        let win = self.window()?;
        let btn = self
            .header_button(&win, &["Search", "Buscar"])
            .ok_or("No se encontró la lupa (Search) del header del chat.")?;
        self.activate_element(&btn)?;
        let header = header_bottom(&win);
        let box_el = wait_until(5000, 200, || {
            self.elements_of(&win, ControlType::Edit, 12, 250)
                .into_iter()
                .find(|e| {
                    e.get_bounding_rectangle()
                        .map(|r| {
                            r.get_width() > 0
                                && r.get_top() <= header
                                && r.get_left() >= CHAT_AREA_X
                        })
                        .unwrap_or(false)
                })
        })
        .ok_or("No apareció el buscador dentro del chat.")?;
        box_el.set_focus().map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_millis(200));
        self.set_text(&box_el, query)?;
        let results = wait_until(4000, 200, || {
            let mut list: Vec<(String, i32)> = Vec::new();
            for ct in [
                ControlType::ListItem,
                ControlType::DataItem,
                ControlType::Group,
            ] {
                for e in self.elements_of(&win, ct, 30, 250) {
                    let Ok(r) = e.get_bounding_rectangle() else {
                        continue;
                    };
                    let n = collapse_ws(&name_of(&e));
                    if n.is_empty()
                        || r.get_width() <= 0
                        || r.get_left() < CHAT_AREA_X
                        || r.get_top() < header
                        || n.chars().count() > 300
                    {
                        continue;
                    }
                    list.push((n, r.get_top()));
                }
            }
            if list.is_empty() {
                None
            } else {
                Some(list)
            }
        });
        // Cerrar la búsqueda.
        let _ = self.send_keys("{esc}");
        std::thread::sleep(Duration::from_millis(250));
        let still = self
            .elements_of(&win, ControlType::Edit, 12, 250)
            .iter()
            .any(|e| {
                e.get_bounding_rectangle()
                    .map(|r| r.get_top() <= header)
                    .unwrap_or(false)
            });
        if still {
            let _ = self.send_keys("{esc}");
        }
        match results {
            None => Ok(format!("(sin resultados para '{query}')")),
            Some(list) => Ok(pick_search_hits(&list, query, limit.max(1)).join("\n")),
        }
    }

    /// Responde citando el último mensaje. En `dry_run` escribe y descarta.
    pub fn reply(&self, contact: &str, text: &str, dry_run: bool) -> Result<String, String> {
        if text.trim().is_empty() {
            return Err("Falta el texto de la respuesta.".to_string());
        }
        self.open_chat(contact)?;
        let win = self.window()?;
        self.open_last_message_menu(&win)?;
        self.click_menu_item(&win, &["Reply", "Responder"])?;
        let edit = wait_until(6000, 200, || self.message_edit(&win).ok())
            .ok_or("No se encontró la caja de mensaje tras pulsar Responder.")?;
        edit.set_focus().map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_millis(250));
        self.set_text(&edit, text)?;
        std::thread::sleep(Duration::from_millis(300));
        if dry_run {
            let _ = self.send_keys("{esc}");
            let _ = self.send_keys("{esc}");
            return Ok(format!("DryRun: respuesta a {contact} no enviada."));
        }
        self.press_enter().map_err(|e| {
            format!("{MAYBE_SENT_PREFIX} falló Enter tras escribir la respuesta: {e}")
        })?;
        std::thread::sleep(Duration::from_millis(800));
        Ok(format!("Respuesta enviada a {contact} (UIA)."))
    }

    /// Identificadores de los elementos visibles de unos tipos (para distinguir lo
    /// que ya estaba en la ventana de lo que aparece al abrir un diálogo).
    fn element_ids(&self, win: &UIElement, types: &[ControlType]) -> HashSet<Vec<i32>> {
        types
            .iter()
            .flat_map(|ct| self.elements_of(win, *ct, 30, 250))
            .filter_map(|e| e.get_runtime_id().ok())
            .collect()
    }

    /// Elementos visibles de un tipo que no estaban en `before`. Lo que no se puede
    /// identificar se descarta: ante la duda no es del diálogo.
    fn new_elements(
        &self,
        win: &UIElement,
        ct: ControlType,
        before: &HashSet<Vec<i32>>,
    ) -> Vec<UIElement> {
        self.elements_of(win, ct, 30, 250)
            .into_iter()
            .filter(|e| {
                is_visible(e)
                    && e.get_runtime_id()
                        .map(|id| !before.contains(&id))
                        .unwrap_or(false)
            })
            .collect()
    }

    /// Título (primer texto) y nombre completo de una fila del diálogo de reenvío.
    fn forward_row(&self, row: &UIElement) -> ForwardRow {
        let title = self
            .elements_of(row, ControlType::Text, 8, 0)
            .iter()
            .map(|t| collapse_ws(&name_of(t)))
            .find(|n| !n.is_empty())
            .unwrap_or_default();
        ForwardRow {
            title,
            label: collapse_ws(&name_of(row)),
        }
    }

    /// Cierra el diálogo de reenvío (Esc puede limpiar antes su buscador).
    fn close_forward_dialog(&self, search: &UIElement) {
        for _ in 0..3 {
            if !is_visible(search) {
                return;
            }
            let _ = self.send_keys("{esc}");
            std::thread::sleep(Duration::from_millis(400));
        }
    }

    /// Reenvía el último mensaje de `contact` al chat `target`. En `dry_run` elige y
    /// comprueba el destinatario, y cierra el diálogo sin enviar.
    ///
    /// Solo usa elementos que aparecen con el diálogo (nunca la lista de chats de
    /// detrás) y exige una única fila con el nombre exacto de `target`.
    pub fn forward(&self, contact: &str, target: &str, dry_run: bool) -> Result<String, String> {
        let target = target.trim().trim_start_matches('@');
        if target.is_empty() {
            return Err("Falta el chat destino del reenvío.".to_string());
        }
        self.open_chat(contact)?;
        let win = self.window()?;
        let before = self.element_ids(
            &win,
            &[
                ControlType::Edit,
                ControlType::DataItem,
                ControlType::ListItem,
                ControlType::CheckBox,
                ControlType::Button,
                ControlType::Text,
            ],
        );
        self.open_last_message_menu(&win)?;
        self.click_menu_item(&win, &["Forward", "Reenviar"])?;
        let search = wait_until(8000, 200, || {
            self.new_elements(&win, ControlType::Edit, &before)
                .into_iter()
                .next()
        });
        let Some(search) = search else {
            let _ = self.send_keys("{esc}");
            return Err("No apareció el diálogo de reenvío.".to_string());
        };
        let result = self.forward_in_dialog(&win, &search, &before, target, dry_run);
        if dry_run || result.is_err() {
            self.close_forward_dialog(&search);
        }
        result
    }

    fn forward_in_dialog(
        &self,
        win: &UIElement,
        search: &UIElement,
        before: &HashSet<Vec<i32>>,
        target: &str,
        dry_run: bool,
    ) -> Result<String, String> {
        self.set_text_keys(search, target)?;
        let area = search.get_bounding_rectangle().map_err(|e| e.to_string())?;
        // Espera a ver al mismo destinatario, sin ambigüedad, en 3 sondeos seguidos.
        let mut problem = String::new();
        let mut last = String::new();
        let mut repeats = 0;
        let row = wait_until(WAIT_MS, 250, || {
            // Un solo tipo de control: así una fila anidada no cuenta dos veces.
            let rows = [
                ControlType::DataItem,
                ControlType::ListItem,
                ControlType::CheckBox,
            ]
            .into_iter()
            .map(|ct| {
                self.new_elements(win, ct, before)
                    .into_iter()
                    .filter(|e| {
                        e.get_bounding_rectangle()
                            .map(|r| {
                                let center = (r.get_left() + r.get_right()) / 2;
                                r.get_top() >= area.get_bottom()
                                    && center >= area.get_left() - 80
                                    && center <= area.get_right() + 80
                            })
                            .unwrap_or(false)
                    })
                    .collect::<Vec<_>>()
            })
            .find(|rows| !rows.is_empty())
            .unwrap_or_default();
            let info: Vec<ForwardRow> = rows.iter().map(|r| self.forward_row(r)).collect();
            match pick_forward_row(&info, target) {
                Ok(i) => {
                    repeats = if info[i].label == last {
                        repeats + 1
                    } else {
                        0
                    };
                    last = info[i].label.clone();
                    (repeats >= 2).then(|| rows[i].clone())
                }
                Err(e) => {
                    problem = e;
                    repeats = 0;
                    last.clear();
                    None
                }
            }
        })
        .ok_or_else(|| {
            if problem.is_empty() {
                format!("La lista de reenvío no se estabilizó para '{target}'.")
            } else {
                problem.clone()
            }
        })?;

        self.activate_element(&row)?;
        // La lista recicla filas: comprobar que la activada sigue siendo la misma.
        pick_forward_row(&[self.forward_row(&row)], target)
            .map_err(|_| format!("La fila de '{target}' cambió al seleccionarla."))?;
        let send = wait_until(4000, 200, || {
            self.new_elements(win, ControlType::Button, before)
                .into_iter()
                .find(|b| label_matches(&name_of(b), &["Send", "Enviar"]))
        })
        .ok_or("No apareció el botón de enviar del diálogo de reenvío.")?;
        // El pie del diálogo, a la altura del botón, nombra a los seleccionados.
        let bar = send.get_bounding_rectangle().map_err(|e| e.to_string())?;
        let selected: Vec<String> = self
            .new_elements(win, ControlType::Text, before)
            .iter()
            .filter(|t| {
                t.get_bounding_rectangle()
                    .map(|r| {
                        let center = (r.get_top() + r.get_bottom()) / 2;
                        center >= bar.get_top()
                            && center <= bar.get_bottom()
                            && r.get_right() <= bar.get_left()
                    })
                    .unwrap_or(false)
            })
            .map(name_of)
            .collect();
        if !forward_selection_ok(&selected, target) {
            return Err(format!(
                "El diálogo no muestra solo a '{target}' como destinatario (muestra: '{}').",
                selected.join(" | ")
            ));
        }
        if dry_run {
            return Ok(format!(
                "DryRun: destinatario '{target}' comprobado; no se reenvió nada."
            ));
        }
        // A partir de aquí no se reintenta: el mensaje pudo salir.
        self.activate_element(&send)
            .map_err(|e| format!("{MAYBE_SENT_PREFIX} falló el botón de reenviar: {e}"))?;
        wait_until(6000, 200, || (!is_visible(search)).then_some(())).ok_or_else(|| {
            format!("{MAYBE_SENT_PREFIX} el diálogo de reenvío a '{target}' sigue abierto; revisa el chat antes de repetir.")
        })?;
        Ok(format!("Último mensaje reenviado a {target} (UIA)."))
    }

    /// Borra el último mensaje. En `dry_run` abre el diálogo y lo cancela.
    pub fn delete_message(&self, contact: &str, dry_run: bool) -> Result<String, String> {
        self.open_chat(contact)?;
        let win = self.window()?;
        self.open_last_message_menu(&win)?;
        self.click_menu_item(&win, &["Delete", "Eliminar"])?;
        std::thread::sleep(Duration::from_millis(400));
        if dry_run {
            let _ = self.send_keys("{esc}");
            let _ = self.send_keys("{esc}");
            return Ok(format!("DryRun: no se borró nada del chat {contact}."));
        }
        if let Some(radio) = wait_until(3000, 200, || {
            self.elements_of(&win, ControlType::RadioButton, 20, 250)
                .into_iter()
                .find(|e| {
                    label_matches(&name_of(e), &["Delete for everyone", "Eliminar para todos"])
                })
        }) {
            let _ = self.activate_element(&radio);
        }
        let confirm = wait_until(4000, 200, || {
            self.elements_of(&win, ControlType::Button, 20, 250)
                .into_iter()
                .find(|e| {
                    let n = name_of(e);
                    n == "Delete" || n == "Eliminar"
                })
        })
        .ok_or("No apareció el diálogo de confirmación de borrado.")?;
        self.activate_element(&confirm)?;
        std::thread::sleep(Duration::from_millis(800));
        Ok("Último mensaje borrado (UIA).".to_string())
    }
}

/// Grupo de mensaje visible (burbuja con hora) del panel derecho.
struct MsgGroup {
    name: String,
    y: i32,
    el: UIElement,
}

/// Borde inferior aproximado de la cabecera del chat.
fn header_bottom(win: &UIElement) -> i32 {
    win.get_bounding_rectangle()
        .map(|r| r.get_top() + HEADER_HEIGHT)
        .unwrap_or(HEADER_HEIGHT)
}

/// ¿El elemento sigue en pantalla? (los ya destruidos fallan al leer su rectángulo)
fn is_visible(el: &UIElement) -> bool {
    el.get_bounding_rectangle()
        .map(|r| r.get_right() > r.get_left() && r.get_bottom() > r.get_top())
        .unwrap_or(false)
}

/// Nombre visible de un elemento (vacío si falla).
pub fn name_of(el: &UIElement) -> String {
    el.get_name().unwrap_or_default()
}

/// Nombre del ejecutable de un proceso (sin extensión) a partir del PID.
#[cfg(windows)]
fn process_name(pid: u32) -> Option<String> {
    use std::os::windows::ffi::OsStringExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(
            desired_access: u32,
            inherit: i32,
            process_id: u32,
        ) -> *mut core::ffi::c_void;
        fn QueryFullProcessImageNameW(
            process: *mut core::ffi::c_void,
            flags: u32,
            exe_name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn CloseHandle(object: *mut core::ffi::c_void) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) };
    unsafe { CloseHandle(handle) };
    if ok == 0 || len == 0 {
        return None;
    }
    let path = std::path::PathBuf::from(std::ffi::OsString::from_wide(&buf[..len as usize]));
    path.file_stem()
        .and_then(|s| s.to_str())
        .map(str::to_string)
}

#[cfg(not(windows))]
fn process_name(_pid: u32) -> Option<String> {
    None
}

/// Rutas típicas de WhatsApp.exe para el respaldo Win32 (mismas que wa.ps1).
fn wa_exe_candidates() -> Vec<String> {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let pf = std::env::var("ProgramFiles").unwrap_or_default();
    let pfx86 = std::env::var("ProgramFiles(x86)").unwrap_or_default();
    let mut out = vec![
        format!("{local}\\WhatsApp\\WhatsApp.exe"),
        format!("{local}\\Programs\\WhatsApp\\WhatsApp.exe"),
        format!("{pf}\\WhatsApp\\WhatsApp.exe"),
        format!("{pfx86}\\WhatsApp\\WhatsApp.exe"),
    ];
    let mut apps: Vec<String> = std::fs::read_dir(format!("{local}\\WhatsApp"))
        .map(|dir| {
            dir.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("app-"))
                .map(|e| e.path().join("WhatsApp.exe").to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    apps.sort();
    apps.reverse();
    out.extend(apps);
    out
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

/// Fila del diálogo de reenvío: título (vacío si no se expone) y nombre completo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForwardRow {
    pub title: String,
    pub label: String,
}

/// Palabras de un nombre, sin acentos, mayúsculas ni signos (conserva otros alfabetos).
fn name_words(s: &str) -> Vec<String> {
    let folded: String = s
        .to_lowercase()
        .chars()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .map(|c| match c {
            'ã' | 'å' => 'a',
            'õ' => 'o',
            'ç' => 'c',
            _ => crate::util::fold(&c.to_string())
                .chars()
                .next()
                .unwrap_or(if c.is_alphanumeric() { c } else { ' ' }),
        })
        .collect();
    folded.split_whitespace().map(str::to_string).collect()
}

/// ¿`name` es exactamente `target`? Nombre completo o el mismo teléfono (con o sin
/// código de país). A diferencia de [`name_matches`], "Ana" no es "Mariana" ni "Ana Ruiz".
/// Misma semántica que `sameRecipient` (lib.js) y `Test-SameRecipient` (wa.ps1).
pub fn same_recipient(name: &str, target: &str) -> bool {
    let target = target.trim().trim_start_matches('@');
    let (n, t) = (name_words(name), name_words(target));
    if n.is_empty() || t.is_empty() {
        // Solo emoji o símbolos: únicamente vale la igualdad literal.
        return !target.is_empty() && name.trim() == target;
    }
    if n == t {
        return true;
    }
    let (dn, dt) = (n.concat(), t.concat());
    let phone = |d: &str| d.len() >= 8 && d.chars().all(|c| c.is_ascii_digit());
    phone(&dn) && phone(&dt) && (dn.ends_with(&dt) || dt.ends_with(&dn))
}

/// ¿La palabra es el sello de una fila de chat (hora, día o fecha)?
fn is_stamp_word(word: &str) -> bool {
    let w = word.trim_end_matches([',', '.']).to_lowercase();
    w.starts_with(|c: char| c.is_ascii_digit()) && (has_time(&w) || has_date_stamp(&w))
        || STAMP_WORDS.contains(&w.as_str())
}

/// Títulos posibles de una fila de chat: lo que hay antes de un sello, o la fila
/// entera. Nunca el último mensaje, que va detrás del sello.
fn chat_row_titles(raw: &str) -> Vec<String> {
    let label = chat_row_label(raw);
    let words: Vec<&str> = label.split(' ').collect();
    (1..=words.len())
        .filter(|k| *k == words.len() || is_stamp_word(words[*k]))
        .map(|k| words[..k].join(" "))
        .collect()
}

/// ¿La fila de la lista es el chat de `target`? Compara el título, no el mensaje.
pub fn chat_row_is(raw: &str, target: &str) -> bool {
    chat_row_titles(raw)
        .iter()
        .any(|t| same_recipient(t, target))
}

/// Elige la fila del chat que se llama exactamente `target`.
///
/// El buscador repite el chat en la sección de mensajes: se ignora si se ve su
/// título. Si no se ven secciones, dos filas iguales pueden ser el mismo chat y se
/// usa la primera (la de chats va antes).
pub fn pick_chat_row(names: &[String], target: &str) -> Result<usize, String> {
    let section = |n: &String, titles: &[&str]| titles.contains(&n.trim().to_lowercase().as_str());
    let end = names
        .iter()
        .position(|n| section(n, &["messages", "mensajes"]))
        .unwrap_or(names.len());
    let has_sections = end < names.len() || names.iter().any(|n| section(n, &["chats"]));
    let mut hits: Vec<usize> = (0..end)
        .filter(|i| chat_row_is(&names[*i], target))
        .collect();
    if hits.len() > 1 {
        // "Ana" y "Ana 🔥" se parecen al ignorar signos: gana la igualdad literal.
        let wanted = collapse_ws(target.trim().trim_start_matches('@')).to_lowercase();
        let literal: Vec<usize> = hits
            .iter()
            .copied()
            .filter(|i| {
                chat_row_titles(&names[*i])
                    .iter()
                    .any(|t| t.to_lowercase() == wanted)
            })
            .collect();
        if !literal.is_empty() {
            hits = literal;
        }
    }
    match hits.as_slice() {
        [] => {
            let similar: Vec<String> = names[..end]
                .iter()
                .filter_map(|n| chat_row_titles(n).into_iter().next())
                .filter(|t| name_matches(t, target))
                .take(5)
                .collect();
            Err(if similar.is_empty() {
                format!("No se encontró el chat '{target}'.")
            } else {
                format!(
                    "No se encontró el chat '{target}' con ese nombre exacto. Parecidos: {}. Usa el nombre completo.",
                    similar.join(", ")
                )
            })
        }
        [_, _, ..] if has_sections => Err(format!(
            "Hay {} chats llamados '{target}': no se abre ninguno para no equivocarse de persona. Cambia el nombre de uno en tus contactos.",
            hits.len()
        )),
        [i, ..] => Ok(*i),
    }
}

/// Elige la única fila que es exactamente `target`. Con cero o varias, error: un
/// reenvío no se puede deshacer, así que no se adivina.
pub fn pick_forward_row(rows: &[ForwardRow], target: &str) -> Result<usize, String> {
    let shown = |r: &ForwardRow| {
        if r.title.is_empty() {
            r.label.clone()
        } else {
            r.title.clone()
        }
    };
    let hits: Vec<usize> = (0..rows.len())
        .filter(|i| same_recipient(&shown(&rows[*i]), target))
        .collect();
    match hits.as_slice() {
        [i] => Ok(*i),
        [] if rows.is_empty() => Err(format!(
            "No se encontró el destino '{target}' en el diálogo de reenvío."
        )),
        [] => {
            Err(format!(
            "Ningún destino se llama exactamente '{target}'. Aparecen: {}. Usa el nombre completo.",
            rows.iter().take(5).map(shown).collect::<Vec<_>>().join(", ")
        ))
        }
        _ => Err(format!(
            "Hay {} destinos llamados '{target}': no se reenvía para no equivocarse de persona.",
            hits.len()
        )),
    }
}

/// ¿El pie del diálogo muestra solo a `target`? Si no expone nombres se acepta: la
/// fila ya se comprobó antes y después de seleccionarla.
pub fn forward_selection_ok(texts: &[String], target: &str) -> bool {
    let names: Vec<&String> = texts
        .iter()
        .filter(|t| {
            let words = name_words(t);
            !words.is_empty() && !words.iter().any(|w| w.starts_with("selec"))
        })
        .collect();
    names.iter().all(|n| same_recipient(n, target))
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

/// Sellos de fila que no son hora ni fecha.
const STAMP_WORDS: [&str; 20] = [
    "today",
    "yesterday",
    "hoy",
    "ayer",
    "lunes",
    "martes",
    "miércoles",
    "miercoles",
    "jueves",
    "viernes",
    "sábado",
    "sabado",
    "domingo",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// ¿El nombre lleva un sello de fila de chat? Hoy es una hora, pero los chats de
/// días anteriores muestran "Yesterday"/"Hoy", un día de semana ("Friday") o la
/// fecha. Exigir solo la hora dejaba fuera a todo chat que no fuera de hoy.
pub fn has_row_stamp(s: &str) -> bool {
    if has_time(s) {
        return true;
    }
    let low = s.to_lowercase();
    if STAMP_WORDS.iter().any(|w| low.contains(w)) {
        return true;
    }
    has_date_stamp(s)
}

/// ¿Contiene algo como `12/12/2026` o `1/2/26`?
fn has_date_stamp(s: &str) -> bool {
    let b: Vec<char> = s.chars().collect();
    let digit = |i: usize| b.get(i).map(|c| c.is_ascii_digit()).unwrap_or(false);
    for i in 0..b.len() {
        // d{1,2}/d{1,2}/d{2,4}
        let mut j = i;
        let mut n1 = 0;
        while digit(j) && n1 < 2 {
            j += 1;
            n1 += 1;
        }
        if n1 == 0 || b.get(j) != Some(&'/') {
            continue;
        }
        j += 1;
        let mut n2 = 0;
        while digit(j) && n2 < 2 {
            j += 1;
            n2 += 1;
        }
        if n2 == 0 || b.get(j) != Some(&'/') {
            continue;
        }
        j += 1;
        let mut n3 = 0;
        while digit(j) && n3 < 4 {
            j += 1;
            n3 += 1;
        }
        if n3 >= 2 {
            return true;
        }
    }
    false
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

/// ¿`s` termina con `suf` sin distinguir mayúsculas? (sin asignar un lowercase largo)
fn ends_with_ci(s: &str, suf: &str) -> bool {
    s.len() >= suf.len()
        && s.get(s.len() - suf.len()..)
            .map(|tail| tail.eq_ignore_ascii_case(suf))
            .unwrap_or(false)
}

/// Recorta del final una hora `H:MM`/`HH:MM` (con a.m./p.m. opcional) y espacios.
pub fn strip_trailing_time(s: &str) -> String {
    let t = s.trim_end();
    let mut head = t;
    for suf in ["a. m.", "p. m.", "a.m.", "p.m.", "am", "pm"] {
        if ends_with_ci(t, suf) {
            head = t[..t.len() - suf.len()].trim_end();
            break;
        }
    }
    strip_time_at_end(head).unwrap_or(t).to_string()
}

/// Si `s` termina en `H:MM`/`HH:MM`, devuelve lo anterior sin espacios finales.
fn strip_time_at_end(s: &str) -> Option<&str> {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    if n < 4
        || chars[n - 3] != ':'
        || !chars[n - 2].is_ascii_digit()
        || !chars[n - 1].is_ascii_digit()
    {
        return None;
    }
    let mut i = n - 3;
    while i > 0 && chars[i - 1].is_ascii_digit() && (n - 3) - i < 2 {
        i -= 1;
    }
    if i == n - 3 {
        return None; // sin dígitos antes de los dos puntos: no es una hora
    }
    let byte: usize = chars[..i].iter().map(|c| c.len_utf8()).sum();
    Some(s[..byte].trim_end())
}

/// Quita el prefijo de estado/no leídos de una fila de chat y colapsa espacios.
pub fn chat_row_label(raw: &str) -> String {
    let mut s = collapse_ws(raw);
    for p in ["Ver estado ", "View status "] {
        if let Some(rest) = strip_prefix_ci(&s, p) {
            s = collapse_ws(rest);
            break;
        }
    }
    collapse_ws(strip_unread_prefix(&s))
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.get(..prefix.len())
        .map(|head| head.eq_ignore_ascii_case(prefix))
        .unwrap_or(false)
    {
        s.get(prefix.len()..)
    } else {
        None
    }
}

/// Quita "N mensajes no leídos" / "N unread messages" del inicio de una fila.
fn strip_unread_prefix(s: &str) -> &str {
    let t = s.trim_start();
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return s;
    }
    let rest = t[digits.len()..].trim_start();
    let low = rest.to_lowercase();
    const PHRASES: &[&str] = &[
        "mensajes no leídos",
        "mensajes no leidos",
        "mensaje no leído",
        "mensaje no leido",
        "mensajes sin leer",
        "mensaje sin leer",
        "mensajes nuevos",
        "mensaje nuevo",
        "unread messages",
        "unread message",
        "new messages",
        "new message",
    ];
    for p in PHRASES {
        if low.starts_with(p) {
            return rest.get(p.len()..).unwrap_or("").trim_start();
        }
    }
    s
}

/// Clave para deduplicar filas: la etiqueta sin la hora final.
pub fn chat_row_key(label: &str) -> String {
    strip_trailing_time(label)
}

/// Filas de chat listas para mostrar: normaliza, exige sello (hora, día o fecha),
/// descarta fijados/sistema y deduplica por nombre sin hora.
pub fn chat_row_labels(names: &[String]) -> Vec<String> {
    let rows: Vec<String> = names.iter().filter(|n| has_row_stamp(n)).cloned().collect();
    dedup_row_labels(&rows)
}

/// Normaliza las filas, descarta fijados/sistema y deduplica por nombre sin hora.
fn dedup_row_labels(names: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for raw in names {
        let label = chat_row_label(raw);
        if label.is_empty() || is_pinned_row(&label) {
            continue;
        }
        if seen.insert(chat_row_key(&label)) {
            out.push(label);
        }
    }
    out
}

/// Página de etiquetas: `limit` (mínimo 1) desde `offset`.
pub fn page_labels(labels: &[String], limit: usize, offset: usize) -> Vec<String> {
    labels
        .iter()
        .skip(offset)
        .take(limit.max(1))
        .cloned()
        .collect()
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
    for p in [
        "Type a message",
        "Escribir un mensaje",
        "Escribe un mensaje",
    ] {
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
        Some(same_recipient(rest, contact))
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

/// ¿El nombre coincide con alguna etiqueta (igual o como prefijo, sin distinguir mayúsculas)?
pub fn label_matches(name: &str, labels: &[&str]) -> bool {
    let n = name.trim().to_lowercase();
    if n.is_empty() {
        return false;
    }
    labels.iter().any(|l| {
        let l = l.to_lowercase();
        n == l || n.starts_with(&l)
    })
}

/// Nombres genéricos de la cabecera que no identifican al contacto (igual que wa.ps1).
pub fn generic_header_name(name: &str) -> bool {
    const GENERIC: &[&str] = &[
        "Search",
        "Buscar",
        "Menu",
        "Menú",
        "Video call",
        "Llamada de vídeo",
        "Voice call",
        "Llamada de voz",
        "Back",
        "Atrás",
        "Attach",
        "Adjuntar",
        "Emoji",
        "Sticker",
        "Stickers",
        "Send",
        "Enviar",
        "Microphone",
        "Micrófono",
        "New chat",
        "Nuevo chat",
        "Profile photo",
        "Foto de perfil",
        "Communities",
        "Comunidades",
        "Status",
        "Estados",
        "Channels",
        "Canales",
        "Settings",
        "Ajustes",
        "Archived",
        "Archivados",
        "Close",
        "Cerrar",
        "Dismiss",
        "Descartar",
        "More options",
        "Más opciones",
        "Add participant",
        "Añadir participante",
        "Group info",
        "Información del grupo",
        "Forward",
        "Reenviar",
        "Reply",
        "Responder",
        "Delete",
        "Eliminar",
        "Download",
        "Descargar",
        "Chat",
        "Conversation",
        "Conversación",
        "WhatsApp",
    ];
    let n = name.trim().to_lowercase();
    GENERIC.iter().any(|g| g.to_lowercase() == n)
}

/// Fila del panel de info de grupo que no es un participante (menús, acciones…).
pub fn group_info_skip(name: &str) -> bool {
    const SKIP: &[&str] = &[
        "Add participant",
        "Añadir participante",
        "Invite via link",
        "Invitar mediante enlace",
        "Group settings",
        "Ajustes del grupo",
        "Exit group",
        "Salir del grupo",
        "Media",
        "Archivos",
        "Links",
        "Enlaces",
        "Muted",
        "Silenciado",
        "Search",
        "Buscar",
        "Close",
        "Cerrar",
        "Back",
        "Atrás",
        "View all",
        "Ver todo",
        "Notifications",
        "Notificaciones",
        "Starred",
        "Destacados",
        "Stickers",
        "GIF",
        "Polls",
        "Encuestas",
        "Events",
        "Eventos",
        "Contacts",
        "Contactos",
    ];
    let n = name.trim().to_lowercase();
    SKIP.iter().any(|p| n.starts_with(&p.to_lowercase()))
}

/// ¿Es la fila del contador "N participantes" / "N participants"?
pub fn is_participants_count(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    let digits: String = n.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return false;
    }
    let rest = n[digits.len()..].trim_start();
    rest.starts_with("participant") || rest.starts_with("participante")
}

/// Quita marcas de admin del nombre y dice si las tenía.
pub fn clean_participant(name: &str) -> (String, bool) {
    let mut s = name.trim().to_string();
    let mut is_admin = false;
    for marker in ["group admin", "administrador del grupo", "admin"] {
        loop {
            let lower = s.to_lowercase();
            let Some(i) = lower.find(marker) else {
                break;
            };
            is_admin = true;
            let bytes = s.as_bytes();
            let mut start = i;
            while start > 0 && matches!(bytes[start - 1], b' ' | b',' | b'\t') {
                start -= 1;
            }
            let mut end = i + marker.len();
            while end < s.len() && matches!(bytes[end], b' ' | b'.' | b',' | b'\t') {
                end += 1;
            }
            s.replace_range(start..end, " ");
        }
    }
    (collapse_ws(&s), is_admin)
}

/// Líneas de participantes del panel de grupo: filtra, deduplica y marca admins.
pub fn group_participant_lines(rows: &[(String, i32, bool)], min_y: i32) -> Vec<String> {
    let mut sorted: Vec<&(String, i32, bool)> = rows.iter().collect();
    sorted.sort_by_key(|(_, y, _)| *y);
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (name, y, child_admin) in sorted {
        if *y < min_y {
            continue;
        }
        let n = collapse_ws(name);
        if n.is_empty() || is_participants_count(&n) || group_info_skip(&n) {
            continue;
        }
        let (clean, admin_in_name) = clean_participant(&n);
        if clean.is_empty() || !seen.insert(clean.clone()) {
            continue;
        }
        let tag = if admin_in_name || *child_admin {
            " [admin]"
        } else {
            ""
        };
        out.push(format!("{clean}{tag}"));
        if out.len() >= 300 {
            break;
        }
    }
    out
}

/// Elige resultados de búsqueda: primero los que mencionan la consulta, sin
/// repetir y con tope; si ninguno la menciona, devuelve todos.
pub fn pick_search_hits(results: &[(String, i32)], query: &str, limit: usize) -> Vec<String> {
    let q = normalize_name(query);
    let mut hits: Vec<&(String, i32)> = results
        .iter()
        .filter(|(n, _)| !q.is_empty() && normalize_name(n).contains(&q))
        .collect();
    if hits.is_empty() {
        hits = results.iter().collect();
    }
    hits.sort_by_key(|(_, y)| *y);
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (n, _) in hits {
        if seen.insert(n.clone()) {
            out.push(n.clone());
        }
        if out.len() >= limit.max(1) {
            break;
        }
    }
    out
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

/// Campo de texto de búsqueda abstraído: el real usa UI Automation y las
/// pruebas usan un doble que registra lo escrito.
pub trait SearchBox {
    fn set(&mut self, text: &str) -> Result<(), String>;
}

/// Buscador real: un Edit de la ventana de WhatsApp.
struct UiaSearchBox<'a> {
    app: &'a WaApp,
    el: UIElement,
}

impl SearchBox for UiaSearchBox<'_> {
    fn set(&mut self, text: &str) -> Result<(), String> {
        // Tecleo real: con ValuePattern WhatsApp no filtra (ver set_text_keys).
        self.app.set_text_keys(&self.el, text)
    }
}

/// Consulta de búsqueda normalizada; `None` si queda vacía.
pub fn normalize_search_query(q: &str) -> Option<String> {
    let q = collapse_ws(q);
    if q.is_empty() {
        None
    } else {
        Some(q)
    }
}

/// Filas de chat de una búsqueda. Además de las filas con sello acepta las que
/// nombran la consulta sin llevarlo: contactos con los que aún no hay chat.
pub fn search_row_labels(names: &[String], query: &str) -> Vec<String> {
    let rows: Vec<String> = names
        .iter()
        .filter(|n| has_row_stamp(n) || name_matches(&chat_row_label(n), query))
        .cloned()
        .collect();
    dedup_row_labels(&rows)
}

/// Filas que coinciden con la consulta (sin acentos ni mayúsculas).
pub fn search_hits(rows: &[String], query: &str) -> Vec<String> {
    rows.iter()
        .filter(|r| name_matches(r, query))
        .cloned()
        .collect()
}

/// Busca en un buscador abstraído: escribe la consulta, espera a que la lista se
/// filtre y SIEMPRE deja el buscador limpio (aunque la escritura o la espera fallen).
pub fn run_search<B: SearchBox>(
    search: &mut B,
    query: &str,
    read_rows: impl FnMut() -> Vec<String>,
) -> Result<Vec<String>, String> {
    run_search_timed(search, query, WAIT_MS, 250, read_rows)
}

/// [`run_search`] con plazos explícitos (las pruebas usan plazos cortos).
///
/// La lista está filtrada cuando cambió respecto a la de antes de escribir y se
/// repite en 3 sondeos seguidos. Si nunca cambia y nada coincide, el filtro no
/// se aplicó: es un error, no "todos los chats son resultados".
pub fn run_search_timed<B: SearchBox>(
    search: &mut B,
    query: &str,
    timeout_ms: u64,
    interval_ms: u64,
    mut read_rows: impl FnMut() -> Vec<String>,
) -> Result<Vec<String>, String> {
    let q = normalize_search_query(query)
        .ok_or_else(|| "Falta el texto a buscar en los chats.".to_string())?;
    let before = search_row_labels(&read_rows(), &q);
    let typed = search.set(&q);
    let mut last: Vec<String> = Vec::new();
    if typed.is_ok() {
        let mut repeats = 0;
        let _ = wait_until(timeout_ms, interval_ms, || {
            let rows = search_row_labels(&read_rows(), &q);
            if rows == last {
                repeats += 1;
            } else {
                repeats = 0;
                last = rows;
            }
            // Una lista vacía puede ser solo la carga: se agota el plazo.
            (repeats >= 2 && !last.is_empty() && last != before).then_some(())
        });
    }
    let _ = search.set(""); // limpieza: el buscador nunca queda con la consulta
    typed?;
    let hits = search_hits(&last, &q);
    if !hits.is_empty() {
        return Ok(hits);
    }
    if last == before {
        return Err(format!("El buscador no filtró la lista para '{q}'."));
    }
    // Lista filtrada sin el texto a la vista: p. ej. se buscó el número de un
    // contacto guardado y la fila solo muestra su nombre.
    Ok(last)
}

/// ¿El nombre de la burbuja parece media (imagen, vídeo, audio, documento…)?
/// Equivale a la expresión regular de `downloadmedia` en wa.ps1.
pub fn is_media_name(name: &str) -> bool {
    let n = name.to_lowercase();
    const WORDS: &[&str] = &[
        "image",
        "imagen",
        "foto",
        "photo",
        "video",
        "vídeo",
        "audio",
        "document",
        "documento",
        "sticker",
        "gif",
        "archivo",
        "file",
        "pdf",
    ];
    const EXTS: &[&str] = &[".jpg", ".jpeg", ".png", ".mp4", ".mp3", ".pdf"];
    WORDS.iter().any(|w| n.contains(w)) || EXTS.iter().any(|e| n.contains(e))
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

    fn fwd(title: &str, label: &str) -> ForwardRow {
        ForwardRow {
            title: title.to_string(),
            label: label.to_string(),
        }
    }

    #[test]
    fn reenvio_exige_el_nombre_exacto() {
        let rows = [
            fwd("Mariana", "Mariana Disponible"),
            fwd("Ana Ruiz", "Ana Ruiz Ocupada"),
            fwd("Ana", "Ana Hola"),
        ];
        // Antes se elegía siempre la primera fila (Mariana).
        assert_eq!(pick_forward_row(&rows, "ana"), Ok(2));
        assert_eq!(pick_forward_row(&rows, "Ana Ruíz"), Ok(1));
        let err = pick_forward_row(&rows[..2], "Ana").unwrap_err();
        assert!(err.contains("Mariana, Ana Ruiz"), "{err}");
        // El texto de estado no cuenta como nombre.
        assert!(pick_forward_row(&[fwd("Beto", "Beto Ana")], "Ana").is_err());
        assert!(pick_forward_row(&[], "Ana").is_err());
        // Sin título expuesto se usa el nombre completo de la fila.
        assert_eq!(pick_forward_row(&[fwd("", "José")], "jose"), Ok(0));
    }

    #[test]
    fn reenvio_no_adivina_entre_homonimos() {
        let rows = [fwd("Ana", "Ana Hola"), fwd("Ana", "Ana Ocupada")];
        let err = pick_forward_row(&rows, "Ana").unwrap_err();
        assert!(err.contains("2 destinos"), "{err}");
    }

    #[test]
    fn destinatarios_y_filas_segun_los_casos_compartidos() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/fixtures/recipients.json");
        let cases: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let check = |key: &str, f: fn(&str, &str) -> bool| {
            for c in cases[key].as_array().unwrap() {
                let (a, b) = (c[0].as_str().unwrap(), c[1].as_str().unwrap());
                assert_eq!(f(a, b), c[2].as_bool().unwrap(), "{key}: {a:?} / {b:?}");
            }
        };
        check("sameRecipient", same_recipient);
        check("chatRow", chat_row_is);
    }

    #[test]
    fn abrir_chat_elige_la_fila_exacta() {
        let v = |rows: &[&str]| rows.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let rows = v(&["Mariana 4:15 PM hola", "Beto 4:10 PM Ana", "Ana 4:00 PM ok"]);
        assert_eq!(pick_chat_row(&rows, "Ana"), Ok(2));
        let err = pick_chat_row(&rows[..2], "Ana").unwrap_err();
        assert!(err.contains("Parecidos: Mariana."), "{err}");
        assert!(pick_chat_row(&[], "Ana").is_err());
        // La igualdad literal desempata nombres que solo difieren en un emoji.
        let emoji = v(&["Chats", "Ana 🔥 4:15 PM", "Ana 4:00 PM"]);
        assert_eq!(pick_chat_row(&emoji, "Ana"), Ok(2));
        assert_eq!(pick_chat_row(&emoji, "Ana 🔥"), Ok(1));
        // Homónimos: error si las secciones permiten saber que son chats distintos.
        let twins = v(&["Chats", "Ana 4:15 PM a", "Ana Ayer b"]);
        assert!(pick_chat_row(&twins, "Ana")
            .unwrap_err()
            .contains("2 chats"));
        // El mismo chat repetido en la sección de mensajes no es ambiguo.
        let hits = v(&["Chats", "Ana 4:15 PM a", "Messages", "Ana Ayer b"]);
        assert_eq!(pick_chat_row(&hits, "Ana"), Ok(1));
        assert_eq!(pick_chat_row(&twins[1..], "Ana"), Ok(0));
    }

    #[test]
    fn pie_del_reenvio_solo_admite_al_destinatario() {
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(forward_selection_ok(&t(&["Ana"]), "Ana"));
        assert!(forward_selection_ok(&t(&["1 seleccionado", "Ana"]), "Ana"));
        assert!(forward_selection_ok(&[], "Ana"));
        assert!(!forward_selection_ok(&t(&["Beto"]), "Ana"));
        assert!(!forward_selection_ok(&t(&["Ana, Beto"]), "Ana"));
        assert!(!forward_selection_ok(&t(&["Ana", "Beto"]), "Ana"));
    }

    #[test]
    fn sello_de_fila_acepta_dia_y_fecha_no_solo_hora() {
        // El caso real que fallaba: chat del viernes buscado por nombre.
        assert!(has_row_stamp("Nativa Friday 😱😱😱😱"));
        assert!(has_row_stamp("Ana Yesterday hola"));
        assert!(has_row_stamp("Ana Hoy hola"));
        assert!(has_row_stamp("Ana 12/12/2026 hola"));
        assert!(has_row_stamp("Ana 4:15 PM"));
        assert!(!has_row_stamp("sin hora"));
        assert!(!has_row_stamp("Ana"));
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
        // Antes "Ana" aceptaba el chat de "Mariana".
        assert_eq!(
            compose_box_matches("Type a message to Mariana", "Ana"),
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

    #[test]
    fn etiquetas_de_menu_coinciden_por_igualdad_o_prefijo() {
        assert!(label_matches("Menu", &["Menu"]));
        assert!(label_matches("More options", &["Menu", "More options"]));
        assert!(label_matches("Mark as read today", &["Mark as read"]));
        assert!(label_matches("marcar como leído", &["Marcar como leído"]));
        assert!(!label_matches("", &["Menu"]));
        assert!(!label_matches("Search", &["Menu"]));
    }

    #[test]
    fn nombres_genericos_del_header_no_identifican_al_contacto() {
        assert!(generic_header_name("Search"));
        assert!(generic_header_name("Más opciones"));
        assert!(!generic_header_name("María José"));
    }

    #[test]
    fn participantes_de_grupo_se_filtran_y_marcan_admins() {
        let rows = vec![
            ("Media".to_string(), 10, false),
            ("5 participants".to_string(), 20, false),
            ("Ana Pérez, admin".to_string(), 30, false),
            ("Beto".to_string(), 40, true),
            ("Ana Pérez".to_string(), 50, false), // duplicado tras limpiar
            ("Exit group".to_string(), 60, false),
            ("Carla Group admin".to_string(), 70, false),
        ];
        let lines = group_participant_lines(&rows, 20);
        assert_eq!(
            lines,
            vec!["Ana Pérez [admin]", "Beto [admin]", "Carla [admin]"]
        );
        // Con min_y alto se descartan las filas de arriba.
        assert!(group_participant_lines(&rows, 80).is_empty());
    }

    #[test]
    fn contador_de_participantes_y_limpieza_de_nombres() {
        assert!(is_participants_count("5 participants"));
        assert!(is_participants_count("12 participantes"));
        assert!(!is_participants_count("participants"));
        assert!(!is_participants_count("Ana"));
        assert_eq!(clean_participant("Ana, admin"), ("Ana".to_string(), true));
        assert_eq!(clean_participant("Beto"), ("Beto".to_string(), false));
        assert_eq!(
            clean_participant("Grupo Administrador del grupo"),
            ("Grupo".to_string(), true)
        );
        assert!(group_info_skip("Añadir participante"));
        assert!(group_info_skip("Buscar"));
        assert!(!group_info_skip("Ana"));
    }

    #[test]
    fn resultados_de_busqueda_prefieren_la_consulta_y_no_repten() {
        let results = vec![
            ("Beto 4:15".to_string(), 30),
            ("factura 42 Ana".to_string(), 20),
            ("factura 42 Ana".to_string(), 10),
            ("Carla".to_string(), 40),
        ];
        assert_eq!(
            pick_search_hits(&results, "factura", 5),
            vec!["factura 42 Ana"]
        );
        assert_eq!(
            pick_search_hits(&results, "zzz", 2),
            vec!["factura 42 Ana", "Beto 4:15"]
        );
        assert_eq!(pick_search_hits(&results, "zzz", 10).len(), 3);
        assert!(pick_search_hits(&[], "x", 3).is_empty());
    }

    struct FakeSearchBox {
        log: Vec<String>,
        fail_first: bool,
    }

    impl SearchBox for FakeSearchBox {
        fn set(&mut self, text: &str) -> Result<(), String> {
            self.log.push(text.to_string());
            if self.fail_first && self.log.len() == 1 {
                Err("no se pudo escribir".to_string())
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn fila_de_chat_normaliza_prefijos_y_espacios() {
        assert_eq!(
            chat_row_label("2 mensajes no leídos Ana 4:15 PM"),
            "Ana 4:15 PM"
        );
        assert_eq!(chat_row_label("Ver estado  Ana   4:15 PM"), "Ana 4:15 PM");
        assert_eq!(
            chat_row_label("1 unread message Beto\n10:05 a.m."),
            "Beto 10:05 a.m."
        );
        assert_eq!(chat_row_label("  \n "), "");
        assert_eq!(
            chat_row_label("Chat fijado Pinned chat"),
            "Chat fijado Pinned chat"
        );
    }

    #[test]
    fn fila_de_chat_exige_hora_y_descarta_fijados() {
        let names = vec![
            "Pinned chat".to_string(),
            "Ana 4:15 PM".to_string(),
            "Beto 10:05".to_string(),
            "Archived".to_string(),
            "Se fijó el chat.".to_string(),
            "".to_string(),
        ];
        assert_eq!(
            chat_row_labels(&names),
            vec!["Ana 4:15 PM".to_string(), "Beto 10:05".to_string()]
        );
        assert!(chat_row_labels(&[]).is_empty());
        assert!(chat_row_labels(&["sin hora".to_string()]).is_empty());
    }

    #[test]
    fn filas_de_chat_deduplican_por_nombre_sin_hora() {
        let names = vec![
            "Ana 4:15 PM".to_string(),
            "Ana 4:16 PM".to_string(),
            "Ana con otro mensaje 5:00".to_string(),
        ];
        assert_eq!(
            chat_row_labels(&names),
            vec![
                "Ana 4:15 PM".to_string(),
                "Ana con otro mensaje 5:00".to_string()
            ]
        );
    }

    #[test]
    fn pagina_respeta_limit_y_offset() {
        let labels: Vec<String> = (1..=6).map(|i| format!("chat {i}")).collect();
        assert_eq!(page_labels(&labels, 3, 0).join(","), "chat 1,chat 2,chat 3");
        assert_eq!(page_labels(&labels, 3, 3).join(","), "chat 4,chat 5,chat 6");
        assert!(page_labels(&labels, 3, 9).is_empty());
        assert_eq!(page_labels(&labels, 0, 0).len(), 1, "limit mínimo 1");
    }

    #[test]
    fn recorte_de_hora_final() {
        assert_eq!(strip_trailing_time("Ana 4:15 PM"), "Ana");
        assert_eq!(strip_trailing_time("Beto 10:05 a.m."), "Beto");
        assert_eq!(strip_trailing_time("12:30"), "");
        assert_eq!(strip_trailing_time("Ana"), "Ana");
        assert_eq!(strip_trailing_time("Ana 4:5 PM"), "Ana 4:5 PM");
        assert_eq!(chat_row_key("Ana 4:15 PM"), "Ana");
    }

    #[test]
    fn consulta_de_busqueda_se_normaliza() {
        assert_eq!(
            normalize_search_query("  factura \n 42 ").as_deref(),
            Some("factura 42")
        );
        assert_eq!(normalize_search_query("   "), None);
        assert_eq!(normalize_search_query(""), None);
    }

    /// Ejecuta una búsqueda con lecturas sucesivas de la lista (la primera es la
    /// de antes de escribir; la última se repite).
    fn search_with(
        search: &mut FakeSearchBox,
        query: &str,
        reads: &[&[&str]],
    ) -> Result<Vec<String>, String> {
        let mut i = 0;
        run_search_timed(search, query, 60, 1, || {
            let rows = reads[i.min(reads.len() - 1)];
            i += 1;
            rows.iter().map(|s| s.to_string()).collect()
        })
    }

    fn fake_box() -> FakeSearchBox {
        FakeSearchBox {
            log: Vec::new(),
            fail_first: false,
        }
    }

    #[test]
    fn busqueda_encuentra_clientes_de_dias_anteriores() {
        let antes: &[&str] = &["Beto 10:05", "Carla 9:00"];
        for fila in [
            "Nativa Friday hola",
            "Nativa Ayer hola",
            "Nativa 12/12/2026 hola",
        ] {
            let got = search_with(&mut fake_box(), "nativa", &[antes, &[fila]]).unwrap();
            assert_eq!(got, vec![fila.to_string()]);
        }
        assert_eq!(
            chat_row_labels(&["Nativa Friday hola".to_string()]),
            vec!["Nativa Friday hola".to_string()],
            "la lista de chats también los muestra"
        );
    }

    #[test]
    fn busqueda_espera_a_que_la_lista_se_filtre() {
        // Las primeras lecturas aún traen la lista sin filtrar.
        let antes: &[&str] = &["Beto 10:05", "Ana Ruiz 9:00"];
        let filtrada: &[&str] = &["Ana Ruiz 9:00", "Ana Gómez Friday"];
        let got = search_with(
            &mut fake_box(),
            "ana",
            &[antes, antes, antes, antes, antes, filtrada],
        )
        .unwrap();
        assert_eq!(got, filtrada);
    }

    #[test]
    fn busqueda_sin_filtrar_no_devuelve_otros_clientes() {
        let antes: &[&str] = &["Beto 10:05", "Carla 9:00"];
        let mut search = fake_box();
        let err = search_with(&mut search, "Ana", &[antes]).unwrap_err();
        assert!(err.contains("no filtró"), "{err}");
        assert_eq!(search.log, vec!["Ana".to_string(), String::new()]);
        // Lista vacía tras filtrar: de verdad no hay resultados.
        assert!(search_with(&mut fake_box(), "Ana", &[antes, &[]])
            .unwrap()
            .is_empty());
    }

    #[test]
    fn busqueda_por_numero_y_contactos_sin_chat() {
        let antes: &[&str] = &["Beto 10:05"];
        // Contacto guardado: la fila muestra el nombre, no el número buscado.
        let got = search_with(&mut fake_box(), "3001112233", &[antes, &["Ana Ayer hola"]]).unwrap();
        assert_eq!(got, vec!["Ana Ayer hola".to_string()]);
        // Contacto sin conversación: la fila no lleva hora ni fecha.
        let got = search_with(
            &mut fake_box(),
            "jose",
            &[antes, &["Contacts", "José Pérez"]],
        );
        assert_eq!(got.unwrap(), vec!["José Pérez".to_string()]);
    }

    #[test]
    fn busqueda_limpia_el_buscador_siempre() {
        let mut search = FakeSearchBox {
            log: Vec::new(),
            fail_first: false,
        };
        let got = search_with(
            &mut search,
            "  Ana  ",
            &[
                &["Beto 10:05", "Ana 4:15 PM", "sin hora"],
                &["Ana 4:15 PM", "sin hora"],
            ],
        )
        .unwrap();
        assert_eq!(got, vec!["Ana 4:15 PM".to_string()]);
        assert_eq!(search.log, vec!["Ana".to_string(), String::new()]);
    }

    #[test]
    fn busqueda_limpia_aunque_falle_escribir() {
        let mut search = FakeSearchBox {
            log: Vec::new(),
            fail_first: true,
        };
        let err = run_search(&mut search, "Ana", || vec!["Ana 4:15 PM".to_string()]).unwrap_err();
        assert!(err.contains("no se pudo escribir"));
        assert_eq!(
            search.log,
            vec!["Ana".to_string(), String::new()],
            "también limpia cuando la escritura falla"
        );

        let mut vacio = FakeSearchBox {
            log: Vec::new(),
            fail_first: false,
        };
        assert!(run_search(&mut vacio, "   ", Vec::new).is_err());
        assert!(vacio.log.is_empty(), "sin consulta no se toca el buscador");
    }

    #[test]
    fn resultados_de_busqueda_prefieren_coincidencias() {
        let rows = vec![
            "Beto 4:15".to_string(),
            "Ana 5:00".to_string(),
            "sin hora".to_string(),
        ];
        assert_eq!(search_hits(&rows, "ana"), vec!["Ana 5:00".to_string()]);
        assert!(search_hits(&rows, "zzz").is_empty());
        assert!(search_hits(&[], "x").is_empty());
    }

    #[test]
    fn nombre_de_media_detecta_tipos() {
        assert!(is_media_name("image 4:15 PM"));
        assert!(is_media_name("Foto recibida"));
        assert!(is_media_name("documento factura.pdf 9:01"));
        assert!(is_media_name("sticker"));
        assert!(!is_media_name("Ana 4:15 PM hola"));
    }

    #[cfg(windows)]
    #[test]
    fn nombre_del_proceso_del_propio_test() {
        let name = process_name(std::process::id()).expect("proceso propio");
        assert!(!name.is_empty());
    }
}
