//! Binario del motor Rust de whatsapp-mcp.

fn main() {
    // El servidor MCP en Rust (JSON-RPC por stdio) se implementa en las siguientes fases.
    // Mientras tanto, la versión JS sigue siendo la que corre en OpenCode.
    println!("whatsapp-mcp (motor Rust) v{}", env!("CARGO_PKG_VERSION"));
    println!("Módulos portados: util, humanizer, i18n (con pruebas). Pendiente: servidor MCP, campañas y control de WhatsApp.");
}
