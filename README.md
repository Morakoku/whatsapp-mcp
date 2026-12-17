# WhatsApp Assistant (CVELIZ)

Asistente propio para controlar la app de WhatsApp de escritorio de este PC, sin vincular dispositivos nuevos ni QR.

## Componentes

| Archivo | Qué hace |
|---|---|
| `wa.ps1` | CLI de control por UI Automation sobre la app de WhatsApp (ventana «WhatsApp Business» / `msedgewebview2`). |
| `mcp-server.js` | Servidor MCP (stdio) que expone `wa.ps1` como herramientas: `wa_open_app`, `wa_list_chats`, `wa_open_chat`, `wa_read_chat`, `wa_send_text`, `wa_send_file`. |
| `wa-toolkit.js` | Toolkit para WhatsApp Web en el navegador (inyectar con browse eval): lectura IndexedDB/DOM. Ver `RESEARCH-WHATSAPP-WEB.md`. |
| `RESEARCH-WHATSAPP-WEB.md` | Fase 1: cómo funciona WhatsApp Web y qué se puede controlar. |

## Uso del CLI

```powershell
# abrir la app si no está abierta y listar chats
powershell -NoProfile -ExecutionPolicy Bypass -File wa.ps1 openapp
powershell -NoProfile -ExecutionPolicy Bypass -File wa.ps1 chats

# abrir un chat / leer los últimos mensajes
powershell -NoProfile -ExecutionPolicy Bypass -File wa.ps1 open -To "@Ejemplo1011"
powershell -NoProfile -ExecutionPolicy Bypass -File wa.ps1 read -To "@Ejemplo1011" -Last 10

# enviar texto (DryRun: escribe y borra sin enviar)
powershell -NoProfile -ExecutionPolicy Bypass -File wa.ps1 send -To "@Ejemplo1011" -Text "Hola" -DryRun
powershell -NoProfile -ExecutionPolicy Bypass -File wa.ps1 send -To "@Ejemplo1011" -Text "Hola"

# enviar archivo con pie de mensaje
powershell -NoProfile -ExecutionPolicy Bypass -File wa.ps1 file -To "@Ejemplo1011" -Path "C:\ruta\doc.pdf" -Caption "Adjunto documento"

# diagnóstico (calibrar si la app cambia de diseño)
powershell -NoProfile -ExecutionPolicy Bypass -File wa.ps1 dump -To "@Ejemplo1011"
```

Probado en vivo: `chats`, `read` (con hora y estado de entrega), `send -DryRun`, `openapp`. El Enter final del envío es el comportamiento estándar de WhatsApp.

## Uso como MCP en OpenCode

Registrado en `C:\Users\edwin\.config\opencode\opencode.json` como `whatsapp-mcp`:

```json
"whatsapp-mcp": { "type": "local", "command": ["node", "C:\\Users\\edwin\\Documents\\Default Project\\whatsapp-assistant\\mcp-server.js"] }
```

### Herramientas (v0.2.0)

**Modo app de escritorio (UI Automation, toma el foco unos segundos):**

| Herramienta | Parámetros | Tipo |
|---|---|---|
| `wa_open_app` | — | Abre la app |
| `wa_list_chats` | — | Solo lectura |
| `wa_open_chat` | `to` | Abre y verifica destinatario |
| `wa_read_chat` | `to`, `last` (1-50) | Solo lectura |
| `wa_send_text` | `to`, `text`, `dryRun` | **Destructiva** (envía) |
| `wa_send_file` | `to`, `path`, `caption`, `dryRun` | **Destructiva** (envía) |

**Modo navegador (segundo plano, no roba el foco - requiere Edge conectado):**

| Herramienta | Parámetros | Tipo |
|---|---|---|
| `waweb_open` | — | Abre/reutiliza la pestaña `whatsapp-web` |
| `waweb_list_chats` | — | Solo lectura (IndexedDB) |
| `waweb_read_chat` | `to`, `last` (1-50) | Solo lectura (DOM) |
| `waweb_send_text` | `to`, `text`, `dryRun` | **Destructiva** (envía) |

- Probado en vivo 2026-12-16: las 4 `waweb_*` (incluido un envío real a +57 300 1112233) y las `wa_*` del modo app.
- Salida: texto + `structuredContent {ok, output}`; errores con `isError:true` y mensajes accionables.
- Seguridad: mínimo 2 s entre envíos reales y bitácora en `audit/whatsapp-mcp-audit.jsonl`.
- Auditoría contra las guías de MCP: ver `AUDIT-MCP-BEST-PRACTICES.md`.

## Fase 2 - Pruebas (2026-12-16)

| Prueba | Resultado |
|---|---|
| MCP `initialize` / `ping` / `tools/list` / `tools/call` | ✅ |
| `openapp` (abre la app si está cerrada) | ✅ |
| `chats` (lista de chats) | ✅ |
| `open` (abrir chat, con verificación de destinatario) | ✅ |
| `read` (últimos mensajes con hora y estado) | ✅ |
| `send -DryRun` (escribe y borra sin enviar) | ✅ |
| `send` real | ✅ enviado a +57 300 1112233 (16/12 5:51 PM, estado Sent→Delivered) |
| `file -DryRun` | ❌ el diálogo nativo de archivos no se abre desde acciones UIA en este equipo |
| Envío de archivo por windows-mcp (app de escritorio) | ✅ `prueba_whatsapp_mcp.txt` enviado a +57 300 1112233 con pie de mensaje |
| `dump` (diagnóstico) | ✅ |
| `wa-toolkit.js` en WhatsApp Web (navegador) | ✅ lectura (chats, contactos, DOM); ❌ subida de archivos |

### Cómo funciona (notas)

- La app real es WhatsApp Desktop (Store, proceso `WhatsApp.Root`) + su contenido en `msedgewebview2`; el árbol UIA útil está en la ventana de contenido.
- Se localiza la ventana por nombre que contenga «WhatsApp» y se prefiere el proceso `msedgewebview2`.
- Abrir chat: foco al buscador → escribir contacto → ↓ → Enter (sin clics por coordenadas, que fallan por DPI). Luego se verifica que la caja de mensaje nombre al destinatario esperado.
- Escribir mensaje: la caja de texto ignora `ValuePattern`; se usan teclas reales (SendKeys).
- El botón Attach solo soporta `ExpandCollapsePattern` (se expande programáticamente); sus ítems de menú soportan `InvokePattern`.
