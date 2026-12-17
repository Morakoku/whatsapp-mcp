# Motor Rust (port de whatsapp-mcp)

Port a Rust de la lógica de `whatsapp-mcp`. Mientras el port avanza, la versión JS sigue siendo la que corre en OpenCode.

## Estado

| Módulo JS | Equivalente Rust | Estado |
|---|---|---|
| `lib.js` | `src/util.rs` | ✅ portado + pruebas |
| `humanizer.js` | `src/humanizer.rs` | ✅ portado + pruebas |
| `i18n.js` | `src/i18n.rs` | ✅ portado + pruebas |
| `campaign.js` | `src/campaign.rs` | ⏳ pendiente |
| `mcp-server.js` (JSON-RPC, tools, resources, prompts) | `src/main.rs` / `src/mcp.rs` | ⏳ pendiente |
| `wa.ps1` (UI Automation) | integración con PowerShell | ⏳ pendiente |

## Requisitos

- Rust estable (probado con 1.100.1, host `x86_64-pc-windows-gnu`; no requiere Visual Studio).
- El toolchain GNU necesita `dlltool` (viene en `...\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained`). Si al compilar aparece `error calling dlltool`, agrega esa carpeta al PATH.

## Uso

```powershell
cd rust
cargo test
cargo run
```
