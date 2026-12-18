//! Binario del motor Rust de whatsapp-mcp: servidor MCP por stdio.
//! Con `--uia-smoke` prueba el acceso nativo a UI Automation (sin PowerShell).

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--uia-smoke") {
        let t0 = std::time::Instant::now();
        match whatsapp_mcp::uia_app::WaApp::new() {
            Ok(app) => {
                println!("WaApp creado en {} ms", t0.elapsed().as_millis());
                match app.window() {
                    Ok(win) => {
                        println!("ventana: {:?} ({} ms)", whatsapp_mcp::uia_app::name_of(&win), t0.elapsed().as_millis());
                        match app.chat_rows(&win) {
                            Ok(rows) => {
                                println!("filas: {} ({} ms)", rows.len(), t0.elapsed().as_millis());
                                for row in rows.iter().take(5) {
                                    println!("  - {}", whatsapp_mcp::uia_app::name_of(row));
                                }
                            }
                            Err(e) => println!("error filas: {e}"),
                        }
                        match app.edits(&win) {
                            Ok(edits) => println!("edits: {} ({} ms)", edits.len(), t0.elapsed().as_millis()),
                            Err(e) => println!("error edits: {e}"),
                        }
                    }
                    Err(e) => println!("error ventana: {e}"),
                }
            }
            Err(e) => println!("error UIA: {e}"),
        }
        return;
    }
    whatsapp_mcp::mcp::serve();
}
