# Motor Rust (port de whatsapp-mcp)

Port a Rust de la lógica de `whatsapp-mcp`. El motor Rust es el vigente (conectado a OpenCode); la versión JS de la raíz queda como referencia congelada.

## Estado

| Módulo JS | Equivalente Rust | Estado |
|---|---|---|
| `lib.js` | `src/util.rs` | ✅ portado + pruebas |
| `humanizer.js` | `src/humanizer.rs` | ✅ portado + pruebas |
| `i18n.js` | `src/i18n.rs` | ✅ portado + pruebas |
| `campaign.js` | `src/campaign.rs` | ✅ portado + pruebas |
| `mcp-server.js` (JSON-RPC, tools, resources, prompts) | `src/mcp.rs` + `src/tools.rs` + `src/dispatch.rs` | ✅ portado (probado en vivo: initialize, tools, resources, prompts, wa_list_chats real) |
| Config/estado/reglas de envío | `src/config.rs`, `src/state.rs`, `src/dispatch.rs` | ✅ portado |
| Ejecutores (PowerShell / CLI browse) | `src/runners.rs` | ✅ portado con timeout y cancelación |
| `wa.ps1` (UI Automation) | integración con PowerShell | ✅ se invoca desde Rust (`wa_ps1_path` en el directorio de trabajo) |

### Notas del port de campañas

- Sin dependencias nuevas: `DateTime` guarda instantes absolutos (ms desde epoch) y calcula la hora local con el offset del sistema una vez por proceso (Windows vía `kernel32`; otras plataformas asumen UTC). El JS usa la zona horaria completa por fecha: un plan que cruce un cambio de horario de verano puede desviarse una hora.
- El CLI de `campaign.js` no se porta; `campaign.rs` expone el planificador (`plan_campaign`), el estado (`load_state`/`save_state`) y los tipos.
- El RNG inyectable es `Fn() -> f64` (no `FnMut`) para respetar `plan_campaign(&PlanInput)`; para secuencias usa `Cell`/`RefCell`. Por defecto se usa el LCG de `humanizer` con semilla del reloj.
- `State.contacts` es `BTreeMap` (orden por clave, no de inserción) y solo conserva `lastAt` de cada contacto: los campos extra de un registro no sobreviven al round-trip JSON.
- `save_state` solo crea directorios dentro del directorio actual o del crate, igual que el JS limita a repo/cwd.

## Requisitos

- Rust estable (probado con 1.100.1, host `x86_64-pc-windows-gnu`; no requiere Visual Studio).
- El toolchain GNU necesita `dlltool` (viene en `...\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained`). Si al compilar aparece `error calling dlltool`, agrega esa carpeta al PATH.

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
