//! uia_app - acceso nativo a UI Automation de WhatsApp, sin arrancar PowerShell.
//! Objetivo: sustituir las llamadas a wa.ps1 por COM directo (mucho más rápido).

use uiautomation::core::UIAutomation;
use uiautomation::types::ControlType;
use uiautomation::UIElement;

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

    /// Primer Edit visible (buscador o caja de mensaje).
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
}

/// Nombre visible de un elemento (vacío si falla).
pub fn name_of(el: &UIElement) -> String {
    el.get_name().unwrap_or_default()
}
