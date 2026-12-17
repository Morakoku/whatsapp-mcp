# Changelog

## [0.1.0-beta] - 2026-12-16

Primera versión pública (Beta 0.01).

### Herramientas MCP
- Modo app de escritorio (UI Automation): `wa_open_app`, `wa_list_chats`, `wa_search_chats`, `wa_open_chat`, `wa_read_chat`, `wa_send_text`, `wa_send_file`.
- Modo navegador en segundo plano (CDP): `waweb_open`, `waweb_list_chats`, `waweb_read_chat`, `waweb_send_text`.
- `wa_help` (tutorial) y `wa_status` (diagnóstico).
- `wa_campaign_plan`: planificador de campañas de reactivación solo para clientes que ya escribieron (cooldown, opt-out, límite diario, horario, copy personalizado y foto por cliente).
- Recursos MCP (documentación del repo) y prompts (`resumir_chat`, `borrador_respuesta`, `reactivar_clientes`).
- `humanizer.js` (copy humano anti-bot) e `i18n.js` (etiquetas ES/EN).

### Motor Rust
- `rust/`: port completo del servidor MCP - `mcp.rs` (JSON-RPC por stdio, hilos por petición, cancelación), `dispatch.rs` (las 14 herramientas, reglas de envío, idempotencia, auditoría), `runners.rs` (subprocesos con timeout que mata el árbol y salida acotada), `config.rs`, `state.rs` (fail-closed y escritura atómica), `campaign.rs`, `util.rs`, `humanizer.rs`, `i18n.rs` y `tools.rs`.
- Binario release optimizado (LTO+strip) de ~0,64 MB; probado en vivo (initialize, tools, resources, prompts y `wa_list_chats` real).
- 37 pruebas Rust (30 unitarias + 7 de integración stdio).

### Empaquetado
- `mcpb/manifest.json`, `smithery.yaml`, `server.json` y `docs/PUBLICACION.md`.

### Seguridad
- Confirmación obligatoria para envíos (`confirm: true` o `dryRun: true`).
- Lista blanca opcional, cooldown por contacto, límite diario, espera mínima y horario de silencio.
- Bitácora de auditoría con rotación.
- Verificación del destinatario antes de escribir y del envío después.

### Calidad
- `lib.js` con utilidades puras y pruebas unitarias (`node --test`).
- CI en GitHub Actions (sintaxis, pruebas y parseo de PowerShell).
- Códigos de error estables `WA_*`, contenido estructurado y anotaciones MCP.
