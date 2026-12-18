# Motor Rust (port de whatsapp-mcp)

Port a Rust de la lógica de `whatsapp-mcp`. El motor Rust es el vigente (conectado a OpenCode); la versión JS de la raíz queda como referencia congelada.

## Estado

| Módulo JS | Equivalente Rust | Estado |
|---|---|---|
| `lib.js` | `src/util.rs` | ✅ portado + pruebas (incluye property tests) |
| `humanizer.js` | `src/humanizer.rs` | ✅ portado + pruebas |
| `i18n.js` | `src/i18n.rs` | ✅ portado + pruebas |
| `campaign.js` | `src/campaign.rs` | ✅ portado + pruebas (incluye property tests de fechas) |
| `mcp-server.js` (JSON-RPC, tools, resources, prompts) | `src/mcp.rs` + `src/tools.rs` + `src/dispatch.rs` | ✅ portado + lotes JSON-RPC, logging y progress |
| Config/estado/reglas de envío | `src/config.rs`, `src/state.rs`, `src/dispatch.rs` | ✅ portado (+ `privacyMode`, `--no-send`, debounce de estado) |
| Ejecutores (PowerShell / CLI browse) | `src/runners.rs` | ✅ portado con timeout, cancelación y aviso de timeout adaptativo |
| Métricas de uso | `src/metrics.rs` | ✅ ring buffer en `audit/wa-metrics.json` + herramienta `wa_metrics` |
| `wa.ps1` (UI Automation) | integración con PowerShell | ✅ se invoca desde Rust (`wa_ps1_path` en el directorio de trabajo) |

## Extras del motor Rust (no están en el JS congelado)

- **`wa_metrics`** (#49/#72): herramienta de solo lectura con contadores por herramienta, errores por código `WA_*` y p50/p95 de duración. Cada `tools/call` se registra en un ring buffer (500 entradas) persistido en `audit/wa-metrics.json` bajo `Mutex`.
- **Lotes JSON-RPC** (#50): una línea con un array de peticiones produce un array de respuestas; las notificaciones dentro del lote no responden y un lote vacío devuelve `-32600`.
- **Capacidades nuevas** (#42/#43/#48): `logging`, `notifications/message` en errores de herramienta, `notifications/progress` cuando la petición trae `_meta.progressToken`, y `experimental: { metrics: {} }`.
- **Paginación por cursor** (#39) en `wa_list_chats`: `cursor` (opaco, codifica el offset) y `nextCursor` en `structuredContent` cuando la página viene llena. `offset` sigue funcionando.
- **`response_format`** (#40) en `wa_read_chat` y `waweb_read_chat`: `concise` (solo texto) o `detailed` (texto + metadatos). Por compatibilidad, `wa_read_chat` usa `concise` por defecto y `waweb_read_chat` usa `detailed`.
- **`--no-send` / `WA_NO_SEND=1`** (#62): bloquea envíos reales aunque vengan con `confirm:true`; `dryRun` sigue permitido.
- **`privacyMode`** (#63) en `wa-config.json`: enmascara los números de contacto en la auditoría (conserva los últimos 4 dígitos).
- **Debounce del estado** (#66): máximo un guardado cada 500 ms por directorio; el último estado pendiente se escribe al salir (`flush`).
- **Timeouts adaptativos** (#74): si un subproceso tarda más del 80% del timeout, la salida incluye un aviso para ajustar `wa-config.json`.
- **Ejecutor inyectable** (#80): `dispatch::Runner` permite probar el despacho con un fake (gate dryRun/confirm, idempotencia, allowlist, cooldown, límite diario, concurrencia).

## Pruebas

`cargo test` cubre unidades, paridad con los fixtures JS e integración por stdio, además de property tests con `proptest` (#79) y fuzz sencillo de líneas/lotes JSON-RPC contra el binario (#64/#65).

> **Nota sobre `proptest`**: se fija en `=1.4.0` (con `tempfile` 3.8.1 y `getrandom` 0.2.10) porque las versiones nuevas arrastran `windows-sys`/`getrandom` con `raw-dylib`, y el toolchain GNU de esta máquina no trae `as.exe` para que `dlltool` genere las librerías de importación. Al actualizar, verifica que `cargo test` siga compilando en `x86_64-pc-windows-gnu`.

### Notas del port de campañas

- Sin dependencias nuevas: `DateTime` guarda instantes absolutos (ms desde epoch) y calcula la hora local con el offset del sistema una vez por proceso (Windows vía `kernel32`; otras plataformas asumen UTC). El JS usa la zona horaria completa por fecha: un plan que cruce un cambio de horario de verano puede desviarse una hora.
- `DateTime::parse` acota el año a ±100 000 000 para que la aritmética en milisegundos nunca desborde `i64`.
- El CLI de `campaign.js` no se porta; `campaign.rs` expone el planificador (`plan_campaign`), el estado (`load_state`/`save_state`) y los tipos.
- El RNG inyectable es `Fn() -> f64` (no `FnMut`) para respetar `plan_campaign(&PlanInput)`; para secuencias usa `Cell`/`RefCell`. Por defecto se usa el LCG de `humanizer` con semilla del reloj.
- `State.contacts` es `BTreeMap` (orden por clave, no de inserción) y solo conserva `lastAt` de cada contacto: los campos extra de un registro no sobreviven al round-trip JSON.
- `save_state` solo crea directorios dentro del directorio actual o del crate, igual que el JS limita a repo/cwd.

## Requisitos

- Rust estable (probado con 1.100.1, host `x86_64-pc-windows-gnu`).
- El toolchain GNU necesita `as.exe` (MinGW-w64; p. ej. `winget install BrechtSanders.WinLibs.POSIX.UCRT`) y `dlltool` (viene en `...\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained`). Agrega ambas carpetas al PATH si al compilar aparecen errores de `dlltool`.

## UIA nativa

`src/uia_app.rs` accede a UI Automation directamente (crate `uiautomation`) sin lanzar PowerShell: ventana, filas de chat, buscador, caja de mensaje, apertura de chat, lectura de mensajes, envío de texto (el `dryRun` escribe y borra sin enviar), marcar leído, info de grupo, búsqueda dentro del chat, responder citando, reenviar y borrar el último mensaje. `dispatch.rs` usa la vía nativa para `wa_open_chat`, `wa_read_chat`, `wa_send_text`, `wa_reply`, `wa_forward`, `wa_delete_message`, `wa_search_in_chat`, `wa_mark_read` y `wa_group_info`, y cae a `wa.ps1` si falla; `WA_FORCE_PS=1` fuerza PowerShell. `wa_delete_message` exige `confirmDelete:true` y su `dryRun` nunca cae a PowerShell (jamás borraría de verdad).

Prueba rápida en vivo (solo lectura, no envía nada):

```powershell
cargo run -- --uia-smoke
```

## Envío de campañas planificadas

`wa_campaign_send` (#46) envía la cola ya planificada por `wa_campaign_plan` (`queue`): respeta `scheduledAt` (espera la pausa humana si no supera `maxWaitSeconds`, 300 s por defecto), aplica el cooldown por contacto y el cupo diario de `campaign-state.json` (`cooldownDays` 30, `maxPerDay` 20), procesa como máximo 10 mensajes por llamada (`maxBatch`) y se detiene ante un fallo devolviendo el progreso parcial. Exige `confirm:true` para enviar; `dryRun:true` escribe y borra sin enviar ni tocar el estado. Cada envío real actualiza `campaign-state.json` (y el estado de límites `wa-state.json`); solo envía texto (`photo` se ignora: usa `wa_send_file`).

### Programación con cron (#50)

No hay automatizaciones creadas. Para ejecutarla periódicamente se usaría el MCP `automation`: una automatización recurrente (p. ej. cada 10 minutos en horario laboral) cuyo prompt llame a `wa_campaign_send` con la cola guardada en un archivo y `{"confirm": true, "maxBatch": 10}`; cada disparo procesa un lote, respeta `scheduledAt` y los límites, y actualiza el estado, así que las siguientes ejecuciones retoman el resto de la cola sin repetir contactos. Alternativa: un job único a la hora del primer `scheduledAt`. Del cron se encargaría el MCP `automation`; este repo no toca el sistema.

## Auditoría cifrada (DPAPI)

Con `"audit": { "encrypt": true }` en `wa-config.json`, cada línea de `audit/whatsapp-mcp-audit.jsonl` se guarda cifrada con DPAPI del usuario (solo esa cuenta de Windows puede descifrarla). `wa_audit_tail` la descifra al mostrarla y `cargo run -- --audit-decrypt` la vuelca en claro por stdout.

## Uso

Ejecuta siempre con **cwd = raíz del repo** (ahí viven `wa.ps1`, `wa-config.json` y `audit/`):

```powershell
# pruebas y compilación (desde cualquier sitio)
cargo test --manifest-path rust/Cargo.toml
cargo build --release --manifest-path rust/Cargo.toml

# arrancar el servidor MCP (desde la raíz del repo)
.\rust\target\release\whatsapp-mcp.exe
```

Contrato de directorio de trabajo: el binario resuelve `wa.ps1`, `wa-config.json`, `audit/` y los documentos de `resources/` respecto al cwd. Si lo lanzas desde otro directorio, no encontrará esos archivos.
