//! Binario del motor Rust de whatsapp-mcp: servidor MCP por stdio.
//! Con `--uia-smoke` prueba el acceso nativo a UI Automation (sin PowerShell);
//! con `--audit-decrypt` descifra la auditoría DPAPI a texto por stdout.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--uia-smoke") {
        let t0 = std::time::Instant::now();
        match whatsapp_mcp::uia_app::WaApp::new() {
            Ok(app) => {
                println!("WaApp creado en {} ms", t0.elapsed().as_millis());
                match app.window() {
                    Ok(win) => {
                        println!(
                            "ventana: {:?} ({} ms)",
                            whatsapp_mcp::uia_app::name_of(&win),
                            t0.elapsed().as_millis()
                        );
                        match app.chat_rows(&win) {
                            Ok(rows) => {
                                println!("filas: {} ({} ms)", rows.len(), t0.elapsed().as_millis());
                                for row in rows.iter().take(5) {
                                    println!("  - {}", whatsapp_mcp::uia_app::name_of(row));
                                }
                            }
                            Err(e) => println!("error filas: {e}"),
                        }
                        match app.list_chats(5, 0) {
                            Ok(chats) => println!("chats (5):\n{chats}"),
                            Err(e) => println!("error chats: {e}"),
                        }
                        match app.status() {
                            Ok(s) => println!("estado: {s}"),
                            Err(e) => println!("error estado: {e}"),
                        }
                        match app.edits(&win) {
                            Ok(edits) => {
                                println!("edits: {} ({} ms)", edits.len(), t0.elapsed().as_millis())
                            }
                            Err(e) => println!("error edits: {e}"),
                        }
                        match app.search_edit(&win) {
                            Ok(e) => println!("buscador: {:?}", whatsapp_mcp::uia_app::name_of(&e)),
                            Err(e) => println!("error buscador: {e}"),
                        }
                        match app.message_edit(&win) {
                            Ok(e) => println!(
                                "caja de mensaje: {:?}",
                                whatsapp_mcp::uia_app::name_of(&e)
                            ),
                            Err(e) => println!("error caja de mensaje: {e}"),
                        }
                    }
                    Err(e) => println!("error ventana: {e}"),
                }
            }
            Err(e) => println!("error UIA: {e}"),
        }
        return;
    }
    // Muestra un chat exportado con `exports.encrypt`.
    if let Some(i) = args.iter().position(|a| a == "--decrypt-export") {
        let file = args.get(i + 1).cloned().unwrap_or_default();
        let plain = std::fs::read_to_string(&file)
            .map_err(|e| e.to_string())
            .and_then(|t| whatsapp_mcp::audit_crypto::decrypt_line(&t));
        match plain {
            Ok(t) => println!("{t}"),
            Err(e) => {
                eprintln!("No se pudo descifrar {file}: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if args.iter().any(|a| a == "--audit-decrypt") {
        let file = whatsapp_mcp::state::data_dir().join("whatsapp-mcp-audit.jsonl");
        match whatsapp_mcp::audit_crypto::decrypt_file(&file) {
            Ok(lines) => {
                for line in lines {
                    println!("{line}");
                }
            }
            Err(e) => println!("error descifrando {}: {e}", file.display()),
        }
        return;
    }
    whatsapp_mcp::mcp::serve();
}
