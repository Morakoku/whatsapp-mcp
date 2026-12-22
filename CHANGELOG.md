# Changelog

## [Sin publicar]

### Añadido
- Contratos explícitos estilo Rattle en el núcleo puro del motor Rust: cada función crítica (límites/cooldown/cupo diario en `campaign.rs`, allowlist/idempotencia/cursores en `dispatch.rs`, `clamp_int`/`mask_contact`/`truncate` en `util.rs`, percentiles, copy y estado fail-closed) documenta `Requires`/`Ensures` y los hace cumplir con `debug_assert!` bajo `cargo test`. Sin adoptar Rattle como motor: sigue siendo Rust.

### Cambiado
- **Nombre exacto para abrir un chat** (app, navegador y `wa.ps1`): "Ana" ya no abre "Mariana" ni "Ana Ruiz". Si no hay coincidencia, el error lista los parecidos. `wa_search_chats` sigue buscando por partes del nombre.
- `wa_forward` exige ahora `dryRun:true` o `confirm:true`, como el resto de envíos, y admite `idempotencyKey`. Ya no usa PowerShell de respaldo (`wa.ps1 forward` queda retirado).

### Corregido
- Los mensajes podían llegar a otra persona: la fila se elegía también por el texto del último mensaje, y tras abrir el chat se aceptaba un nombre parecido o el del chat anterior. Ahora se compara solo el título y se espera a que la caja o la cabecera nombren al destinatario.
- Dos operaciones simultáneas podían cambiar de chat a mitad de un envío. WhatsApp se usa ahora de una en una por canal; en el motor Rust, también entre varios agentes abiertos a la vez. Una petición cancelada mientras espera ya no se ejecuta.
- Con `wa-config.json` dañado (o con tipos equivocados en sus reglas) se perdían la lista blanca y los límites sin avisar. Ahora se bloquean los envíos reales. Lo mismo con `wa-optout.json`.
- El motor Node no consultaba la lista de «no contactar» (`audit/wa-optout.json`). Ahora la respeta en todos los envíos y campañas, comparte el archivo con el motor Rust y suma `wa_optout_add` y `wa_optout_list`. En ambos motores se reconocen también los nombres en otros alfabetos o solo con emojis, y las campañas excluyen por nombre o por número con y sin código de país.
- `wa_forward` podía reenviar a otra persona: elegía la primera fila del diálogo sin comprobarla. Ahora solo mira el diálogo de reenvío, exige una única coincidencia exacta con el destino, la comprueba de nuevo tras seleccionarla y, si hay duda, no envía.
- `wa_forward` se saltaba las reglas de envío: ahora respeta `WA_NO_SEND`, opt-out, lista blanca, cooldown, límite diario y horario de silencio **del destinatario**. `privacyMode` también enmascara el destino en la auditoría.
- Búsqueda de clientes (`wa_search_chats`, `wa_contact_lookup`, `wa_list_chats` y `selectchat`): la corrección de la apertura de chat no se había aplicado aquí. Ahora escribe con teclas reales, espera a que la lista se filtre, incluye chats de días anteriores y contactos sin conversación, y ya no devuelve otros clientes cuando el filtro no se aplicó.
- Navegador (`waweb_*`): el chat se localiza sin distinguir acentos y se esperan los resultados hasta ~8 s en lugar de mirar una sola vez.
- Apertura de chat por buscador (`wa.ps1` y UIA nativa): tres defectos encadenados. (1) El sondeo de "lista estable" corría en un scriptblock de `Wait-Until` cuyo scope se reinicia en cada sondeo, así que el contador de estabilidad nunca avanzaba y siempre daba timeout. (2) Solo se aceptaban filas con hora (`10:30 AM`); los chats de días anteriores muestran `Yesterday`, un día de semana o la fecha y quedaban fuera para siempre. (3) El texto del buscador se ponía con `ValuePattern.SetValue`: el valor se leía de vuelta pero WhatsApp no filtra sin eventos de teclado. Ahora: bucle de sondeo normal, sello de fila = hora|día|fecha, y tecleo real con foco + Ctrl+A + Supr + texto.

## [0.1.1] - 2026-12-17

### Añadido
- Catálogo MCP ampliado a **43 herramientas** en el motor Rust: 7 de app (`wa_reply`, `wa_forward`, `wa_delete_message`, `wa_search_in_chat`, `wa_download_media`, `wa_mark_read`, `wa_group_info`), 14 del asistente (`wa_copy_generate`, `wa_export_chat`, `wa_contact_lookup`, `wa_optout_add/list`, `wa_templates_save/list`, `wa_config_get/set`, `wa_audit_tail`, `wa_idem_clear`, `wa_health`, `wa_unread_summary`, `wa_campaign_apply`) y 7 de navegador (`waweb_status`, `waweb_search_messages`, `waweb_send_file`, `waweb_reply`, `waweb_mark_read`, `waweb_download_media`, `waweb_export_contacts`), más `wa_metrics`.
- `wa.ps1`: `contactinfo`, `archive`, `pin`/`unpin`, `mute`, `labels`, `readreceipts`, `blockcontact`, `history`, `selectchat`, `typing` y `-Slow` en `send`/`reply`.
- GIF demo v3 en el README (guion TÚ → AGENTE → WHATSAPP).
- Métricas de uso (`wa_metrics`), lotes JSON-RPC, property tests y pruebas de concurrencia, cancelación y rotación de auditoría.

### Cambiado
- El motor Rust es la implementación vigente (OpenCode ya ejecuta su binario); el servidor JS queda como referencia.
- Versión unificada a `0.1.1` en todos los manifiestos y documentos.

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
