# whatsapp-mcp · Beta 0.01

<img src="assets/banner.svg" alt="whatsapp-mcp" width="100%">

**Asistente MCP para controlar la app de WhatsApp de escritorio (Windows) ya vinculada en tu PC - sin QR, sin sesiones nuevas.**

> 🧪 **Beta 0.01** (`0.1.0-beta`): es una versión temprana. Se aceptan comentarios, reportes y personas que quieran ayudar a mejorarla. Ver [Contribuir](#contribuir).

## Motores

El motor vigente es **Rust** (`rust/`); la implementación JavaScript de la raíz queda como referencia/legado.

```
Canales
  App de escritorio (UI Automation, roba foco)  ── wa_*     ── wa.ps1
  WhatsApp Web en Edge (CDP, segundo plano)      ── waweb_*  ── CLI browse

Motores
  Rust  rust/  = motor en uso  (main.rs → mcp.rs → dispatch.rs → runners.rs)
  JS    raíz   = referencia    (mcp-server.js → wa-toolkit.js)
```

Detalle del port y de los módulos Rust: [rust/README.md](rust/README.md).

## Qué hace

Expone WhatsApp como herramientas MCP para que cualquier agente (OpenCode, Claude Code, etc.) pueda leer chats y enviar mensajes, por dos canales:

| Canal | Cómo | Roba foco? |
|---|---|---|
| **App de escritorio** (UI Automation) | Controla la app real de WhatsApp instalada en Windows | Sí, unos segundos |
| **Navegador en segundo plano** (CDP) | Opera una pestaña propia de WhatsApp Web en Edge | No |

## Herramientas

**Modo app (`wa_*`):**

| Herramienta | Parámetros | Tipo |
|---|---|---|
| `wa_help` | — | Tutorial |
| `wa_status` | — | Diagnóstico (app + navegador) |
| `wa_open_app` | — | Abre la app |
| `wa_list_chats` | `limit`, `offset` | Solo lectura |
| `wa_search_chats` | `to` | Solo lectura |
| `wa_open_chat` | `to` | Abre y verifica destinatario |
| `wa_read_chat` | `to`, `last` (1-50) | Solo lectura |
| `wa_send_text` | `to`, `text`, `dryRun`, `confirm`, `idempotencyKey` | Destructiva (envía) |
| `wa_send_file` | `to`, `path`, `caption`, `dryRun`, `confirm`, `idempotencyKey` | Destructiva (envía) |
| `wa_campaign_plan` | `clients[]`, `template`, `variants`, `cooldownDays`, `maxPerDay`, `minGapSeconds`, `maxGapSeconds`, `quietHours` | Planifica campañas (no envía) |

**Modo navegador (`waweb_*`, segundo plano):**

| Herramienta | Parámetros | Tipo |
|---|---|---|
| `waweb_open` | — | Abre/reutiliza la pestaña |
| `waweb_list_chats` | — | Solo lectura |
| `waweb_read_chat` | `to`, `last` (1-50) | Solo lectura |
| `waweb_send_text` | `to`, `text`, `dryRun`, `confirm`, `idempotencyKey` | Destructiva (envía) |

**Seguridad de envío:** un envío real exige `confirm: true` (o `dryRun: true` para revisar sin enviar). Además hay cooldown por contacto, límite diario, espera mínima entre envíos, lista blanca opcional y bitácora en `audit/`.

**Ojo con `idempotencyKey`:** los resultados se conservan 24 h solo para envíos reales, pero una clave usada queda reservada 5 minutos: no reutilices la misma clave entre un ensayo y el envío real (usa claves distintas).

**Prompts y recursos MCP:** el servidor también ofrece prompts (`resumir_chat`, `borrador_respuesta`, `reactivar_clientes`) y recursos con la documentación del repo. `wa_send_file` acepta archivos de hasta 100 MB y solo rutas absolutas (las UNC están bloqueadas).

**Modo navegador:** `waweb_*` requiere el CLI `browse` instalado (`~/.local/bin/browse.exe`) y Edge conectado; si falta, las herramientas devuelven un error explicativo y el resto sigue funcionando.

## Configuración

Copia `wa-config.example.json` como `wa-config.json` (queda ignorado por git) para ajustar:

- `allowlist`: contactos permitidos (vacía = todos)
- `cooldownHoursPerContact` / `dailyLimitPerContact`: reglas anti-spam
- `quietHours`: horario de silencio (opcional)
- `timeouts`: límites de tiempo por herramienta
- `audit`: tamaño y rotación de la bitácora

## Requisitos

- Windows 10/11 con la app de WhatsApp de escritorio vinculada (modo app) y/o Edge conectado con WhatsApp Web (modo navegador).
- **Motor Rust (en uso):** el `.exe` ya compilado (`rust\target\release\whatsapp-mcp.exe`) o el toolchain Rust 1.89+ para compilarlo.
- **Motor JS (referencia):** Node.js 18+.
- PowerShell 5.1+ (viene con Windows).
- CLI `browse` para el canal navegador (`waweb_*`).

## Instalación rápida

**Motor Rust (recomendado):**

1. Compila (o usa el binario ya compilado):
   ```powershell
   cargo build --release --manifest-path rust/Cargo.toml
   ```
2. Regístralo en tu cliente (ejemplo OpenCode, `opencode.json`). **Importante: el `cwd` debe ser la raíz del repo** (ahí viven `wa.ps1`, `wa-config.json` y `audit/`):
   ```json
   "whatsapp-mcp": {
     "type": "local",
     "command": ["C:\\ruta\\al\\repo\\rust\\target\\release\\whatsapp-mcp.exe"],
     "cwd": "C:\\ruta\\al\\repo"
   }
   ```

**Motor JS (referencia/legado):**

1. Clona el repo:
   ```powershell
   git clone https://github.com/Morakoku/whatsapp-mcp.git
   cd whatsapp-mcp
   ```
2. Registra el MCP en tu cliente (ejemplo OpenCode, `opencode.json`):
   ```json
   "whatsapp-mcp": {
     "type": "local",
     "command": ["node", "C:\\ruta\\al\\repo\\mcp-server.js"]
   }
   ```
3. Listo: tu agente ya tiene las herramientas `wa_*` / `waweb_*`.

## Buenos usos

- «Léeme los mensajes de este contacto y resúmeme qué me pidieron.»
- «Envíale la factura PDF a este cliente con una nota corta.» (usa `dryRun` primero)
- «Dime qué mensajes sin leer tengo.»

**Consejos:** pasa el contacto tal como aparece en WhatsApp («@contacto» o «+57 300 000 0000»); usa `dryRun: true` para verificar el texto antes de enviar; cada envío real queda en `audit/whatsapp-mcp-audit.jsonl`; hay un mínimo de 2 s entre envíos.

## Cómo está hecho

- `wa.ps1` - control de la app de escritorio por UI Automation (PowerShell).
- `mcp-server.js` - servidor MCP (stdio) que expone las herramientas, con esquemas estrictos, anotaciones, validación, límite de frecuencia y bitácora.
- `wa-toolkit.js` - utilidades para WhatsApp Web en el navegador (IndexedDB/DOM).
- `lib.js` - utilidades puras (normalización, límites, códigos de error) con pruebas unitarias.
- `campaign.js` - planificador de campañas de reactivación SOLO para clientes que ya escribieron (cooldown, opt-out, copy personalizado, ritmo humano). Ver [docs/CAMPANAS.md](docs/CAMPANAS.md).
- `i18n.js` - etiquetas ES/EN de la interfaz de WhatsApp y detección de idioma.
- `mcpb/`, `smithery.yaml`, `server.json` - empaquetado y publicación del MCP. Ver [docs/PUBLICACION.md](docs/PUBLICACION.md).
- `tests/` - pruebas (`node --test tests/`).
- Documentación técnica: [RESEARCH-WHATSAPP-WEB.md](RESEARCH-WHATSAPP-WEB.md) y [AUDIT-MCP-BEST-PRACTICES.md](AUDIT-MCP-BEST-PRACTICES.md).

## Límites conocidos

- El envío de archivos por el CLI requiere que el diálogo nativo de archivos sea accesible; en algunos equipos no lo es (se usa el canal navegador u otra herramienta de escritorio).
- La lectura de texto en el navegador se hace del DOM renderizado (el contenido de IndexedDB está cifrado por WhatsApp).
- Es Windows-first.

## Solución de problemas

- **«Ventana de WhatsApp no encontrada»** - abre la app con `wa_open_app` (o a mano) y reintenta.
- **«El chat abierto no parece ser X»** - usa el nombre exacto como aparece en `wa_list_chats` (o el número completo).
- **«No se encontró la caja de mensaje»** - cierra modales/ventanas emergentes de WhatsApp y reintenta.
- **«CLI browse no encontrado»** - instala `browse` o define `BROWSE_BIN` con su ruta; el modo navegador no funciona sin él.
- **La ventana no recibe foco** - evita usar el mouse/teclado mientras el MCP opera la app (toma el control unos segundos).
- **Un envío no aparece** - usa `wa_read_chat` para verificarlo o repite con `dryRun: true` para inspeccionar el texto.

## Contribuir

¡Bienvenidas ideas, comentarios y ayuda!

- 🐞 **Reporta un problema**: abre un *issue* con qué pasó, qué esperabas y tu versión de Windows/WhatsApp.
- 💡 **Sugiere una mejora**: issues con la etiqueta de idea; cuéntanos tu caso de uso.
- 🤝 **Quieres ayudar**: comenta en un issue o manda un PR. Áreas abiertas: envío de archivos por navegador, búsqueda dentro de chats, más idiomas de interfaz, empaquetado como `.mcpb`/instalador, pruebas en otras versiones de WhatsApp.
- 🔧 **Código**: mantén el estilo existente (CommonJS en Node, PowerShell 5.1), usa mensajes de error accionables y actualiza la documentación de la herramienta que toques.

Ver [CONTRIBUTING.md](CONTRIBUTING.md) para el detalle.

## Licencia

[MIT](LICENSE) © Veyra Soluciones

---

*Hecho con cariño para automatizar cosas pequeñas y útiles. Beta 0.01 - esperamos tu feedback.*
