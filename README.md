# whatsapp-mcp · Beta 0.1.1

[![CI](https://github.com/Morakoku/whatsapp-mcp/actions/workflows/ci.yml/badge.svg)](https://github.com/Morakoku/whatsapp-mcp/actions/workflows/ci.yml)
[![Licencia: MIT](https://img.shields.io/badge/licencia-MIT-green.svg)](LICENSE)
[![Beta 0.1.1](https://img.shields.io/badge/versi%C3%B3n-0.1.0--beta-orange.svg)](CHANGELOG.md)
[![Transporte: stdio](https://img.shields.io/badge/transporte-stdio-blue.svg)](#clientes)
[![Windows: modo app](https://img.shields.io/badge/Windows-modo%20app-0078D6.svg)](#requisitos)
[![Rust: motor opcional](https://img.shields.io/badge/Rust-motor%20opcional-CE422B.svg)](rust/README.md)

<img src="assets/banner.svg" alt="whatsapp-mcp" width="100%">

**Servidor MCP estándar (stdio) para WhatsApp: lee chats y envía mensajes desde cualquier agente (OpenCode, Claude Code/Desktop, Codex, Cursor…) usando la cuenta ya vinculada en tu PC - sin QR, sin sesiones nuevas.**

> 🧪 **Beta 0.1.1** (`0.1.1`): es una versión temprana. Se aceptan comentarios, reportes y personas que quieran ayudar a mejorarla. Ver [Contribuir](#contribuir).

![Demo: leer, enviar con dryRun y planificar una campaña](assets/demo.gif)

> 🎬 Animación ilustrativa con datos ficticios (sin ningún contacto real). Si quieres una grabación real de pantalla, el guion y cómo grabarlo están en [docs/DEMO.md](docs/DEMO.md).

## Motores y canales

El **canal de distribución** es el servidor MCP estándar (stdio) del paquete npm: `mcp-server.js` + `lib.js` (Node.js 18+). Habla MCP normal, así que funciona igual en cualquier cliente (OpenCode, Claude Code/Desktop, Codex, Cursor…).

El **motor Rust** (`rust/`) es un port completo y **opcional**, pensado para desarrollo local en Windows (binario único y más rápido). **No es el canal de distribución**: no se publica en npm.

```
Canales
  App de escritorio (UI Automation, roba foco)  ── wa_*     ── wa.ps1   (requiere Windows)
  WhatsApp Web en segundo plano (CDP)           ── waweb_*  ── CLI browse

Motores
  JS    raíz   = servidor que se distribuye  (mcp-server.js → wa-toolkit.js)
  Rust  rust/  = motor opcional de desarrollo (main.rs → mcp.rs → dispatch.rs → runners.rs)
```

Detalle del port y de los módulos Rust: [rust/README.md](rust/README.md).

## Qué hace

Expone WhatsApp como herramientas MCP para que cualquier agente (OpenCode, Claude Code/Desktop, Codex, Cursor, etc.) pueda leer chats y enviar mensajes, por dos canales:

| Canal | Cómo | Roba foco? |
|---|---|---|
| **App de escritorio** (UI Automation, solo Windows) | Controla la app real de WhatsApp instalada en Windows | Sí, unos segundos |
| **Navegador en segundo plano** (CDP) | Opera una pestaña propia de WhatsApp Web en un navegador soportado | No |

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

**Modo navegador:** `waweb_*` requiere el CLI `browse` instalado (`~/.local/bin/browse.exe`) y un navegador soportado conectado (Edge/Chrome); si falta, las herramientas devuelven un error explicativo y el resto sigue funcionando.

## Clientes

El servidor habla MCP estándar por **stdio**, así que el mismo comando sirve en cualquier cliente:

```powershell
npx -y @morakoku/whatsapp-mcp
```

Si el paquete aún no está publicado en npm, clona el repo y usa `node mcp-server.js` (misma configuración, cambiando `command`/`args`). Solo cambia **dónde** se declara el servidor en cada cliente:

| Cliente | Archivo / comando |
|---|---|
| OpenCode | `opencode.json` |
| Claude Code | `claude mcp add` o `.mcp.json` |
| Claude Desktop | `claude_desktop_config.json` |
| Codex | `~/.codex/config.toml` (TOML) |
| Cursor | `~/.cursor/mcp.json` o `.cursor/mcp.json` |

**OpenCode** (`opencode.json`):

```json
{
  "mcp": {
    "whatsapp-mcp": {
      "type": "local",
      "command": ["npx", "-y", "@morakoku/whatsapp-mcp"],
      "enabled": true
    }
  }
}
```

**Claude Code** (terminal):

```powershell
claude mcp add whatsapp-mcp -- npx -y @morakoku/whatsapp-mcp
```

o en `.mcp.json`:

```json
{
  "mcpServers": {
    "whatsapp-mcp": {
      "command": "npx",
      "args": ["-y", "@morakoku/whatsapp-mcp"]
    }
  }
}
```

**Claude Desktop** (`claude_desktop_config.json`):

```json
{
  "mcpServers": {
    "whatsapp-mcp": {
      "command": "npx",
      "args": ["-y", "@morakoku/whatsapp-mcp"]
    }
  }
}
```

**Codex** (`~/.codex/config.toml`, en TOML):

```toml
[mcp_servers.whatsapp-mcp]
command = "npx"
args = ["-y", "@morakoku/whatsapp-mcp"]
```

**Cursor** (`.cursor/mcp.json`):

```json
{
  "mcpServers": {
    "whatsapp-mcp": {
      "command": "npx",
      "args": ["-y", "@morakoku/whatsapp-mcp"]
    }
  }
}
```

Notas:
- Durante la beta el paquete se publica con el tag `beta`: si `latest` aún no existe, usa `@morakoku/whatsapp-mcp@beta` (`npx -y @morakoku/whatsapp-mcp@beta`).
- En Windows, si `npx` no arranca desde el cliente, usa `cmd /c npx -y @morakoku/whatsapp-mcp` o la ruta completa a `npx.cmd`.
- `wa-config.json` se lee del directorio de trabajo del servidor; si tu cliente permite `cwd`, apunta a la carpeta donde tengas tu configuración (y `audit/`).
- Para usar el motor Rust opcional en desarrollo, registra el `.exe` con `cwd` = raíz del repo (ver [Instalación rápida](#instalación-rápida)).

**Catálogo completo (motor Rust, 43 herramientas):** además de las de arriba incluye `wa_metrics`, `wa_reply`, `wa_forward`, `wa_delete_message`, `wa_search_in_chat`, `wa_download_media`, `wa_mark_read`, `wa_group_info`, `wa_copy_generate`, `wa_export_chat`, `wa_contact_lookup`, `wa_optout_add/list`, `wa_templates_save/list`, `wa_config_get/set`, `wa_audit_tail`, `wa_idem_clear`, `wa_health`, `wa_unread_summary`, `wa_campaign_apply` y las `waweb_*` (`status`, `search_messages`, `send_file`, `reply`, `mark_read`, `download_media`, `export_contacts`). Lista viva disponible con `wa_help`.

## Configuración

Copia `wa-config.example.json` como `wa-config.json` (queda ignorado por git) para ajustar:

- `allowlist`: contactos permitidos (vacía = todos)
- `cooldownHoursPerContact` / `dailyLimitPerContact`: reglas anti-spam
- `quietHours`: horario de silencio (opcional)
- `timeouts`: límites de tiempo por herramienta
- `audit`: tamaño y rotación de la bitácora

## Requisitos

- **Node.js 18+** para el servidor npm/npx (canal de distribución). Alternativa: el `.exe` del motor Rust opcional.
- **Windows 10/11** para el modo app (UI Automation + PowerShell), con la app de WhatsApp de escritorio vinculada.
- **Navegador soportado + CLI `browse`** para el modo navegador (`waweb_*`); puede usarse en Windows, macOS o Linux donde `browse` funcione.
- PowerShell 5.1+ (viene con Windows; solo para el modo app).
- **Rust 1.89+ solo si quieres compilar el motor opcional** (`rust/`).

## Instalación rápida

**Opción A - npm/npx (canal de distribución):**

```powershell
npx -y @morakoku/whatsapp-mcp
```

Regístralo en tu cliente como se explica en [Clientes](#clientes). Si el paquete todavía no está publicado, usa la opción B.

**Opción B - desde el repo:**

```powershell
git clone https://github.com/Morakoku/whatsapp-mcp.git
cd whatsapp-mcp
node mcp-server.js
```

Y en tu cliente (ejemplo con el formato `mcpServers` de Claude/Cursor):

```json
{
  "mcpServers": {
    "whatsapp-mcp": {
      "command": "node",
      "args": ["C:\\ruta\\al\\repo\\mcp-server.js"]
    }
  }
}
```

**Motor Rust opcional (desarrollo local en Windows):**

1. Compílalo (o usa el binario ya compilado):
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

Listo: tu agente ya tiene las herramientas `wa_*` / `waweb_*`.

## Buenos usos

- «Léeme los mensajes de este contacto y resúmeme qué me pidieron.»
- «Envíale la factura PDF a este cliente con una nota corta.» (usa `dryRun` primero)
- «Dime qué mensajes sin leer tengo.»

**Consejos:** pasa el contacto tal como aparece en WhatsApp («@contacto» o «+57 300 000 0000»); usa `dryRun: true` para verificar el texto antes de enviar; cada envío real queda en `audit/whatsapp-mcp-audit.jsonl`; hay un mínimo de 2 s entre envíos.

## Cómo está hecho

- `mcp-server.js` - **servidor MCP que se distribuye por npm** (stdio), con esquemas estrictos, anotaciones, validación, límite de frecuencia y bitácora.
- `rust/` - **motor opcional de desarrollo** en Rust: port completo del servidor (JSON-RPC por stdio, las 14 herramientas, reglas de envío, idempotencia y auditoría). No se distribuye por npm. Ver [rust/README.md](rust/README.md).
- `wa.ps1` - control de la app de escritorio por UI Automation (PowerShell).
- `wa-toolkit.js` - utilidades para WhatsApp Web en el navegador (IndexedDB/DOM).
- `lib.js` - utilidades puras (normalización, límites, códigos de error) con pruebas unitarias.
- `campaign.js` - planificador de campañas de reactivación SOLO para clientes que ya escribieron (cooldown, opt-out, copy personalizado, ritmo humano). Ver [docs/CAMPANAS.md](docs/CAMPANAS.md).
- `i18n.js` - etiquetas ES/EN de la interfaz de WhatsApp y detección de idioma.
- `mcpb/`, `smithery.yaml`, `server.json` - empaquetado y publicación del MCP. Ver [docs/PUBLICACION.md](docs/PUBLICACION.md).
- `docs/` - guías: publicación, campañas, demo en GIF, ideas de contribución, GitHub Pages, release y tutorial en video.
- `tests/` - pruebas (`node --test tests/`).
- Documentación técnica: [RESEARCH-WHATSAPP-WEB.md](RESEARCH-WHATSAPP-WEB.md) y [AUDIT-MCP-BEST-PRACTICES.md](AUDIT-MCP-BEST-PRACTICES.md).

## Límites conocidos

- El envío de archivos por el CLI requiere que el diálogo nativo de archivos sea accesible; en algunos equipos no lo es (se usa el canal navegador u otra herramienta de escritorio).
- La lectura de texto en el navegador se hace del DOM renderizado (el contenido de IndexedDB está cifrado por WhatsApp).
- La automatización de la app de escritorio (UI Automation) requiere Windows. El servidor MCP es estándar (stdio): el agente puede correr en otro sistema, y el modo navegador funciona donde haya un navegador soportado y el CLI `browse`.

## Solución de problemas

- **«Ventana de WhatsApp no encontrada»** - abre la app con `wa_open_app` (o a mano) y reintenta.
- **«El chat abierto no parece ser X»** - usa el nombre exacto como aparece en `wa_list_chats` (o el número completo).
- **«No se encontró la caja de mensaje»** - cierra modales/ventanas emergentes de WhatsApp y reintenta.
- **«CLI browse no encontrado»** - instala `browse` o define `BROWSE_BIN` con su ruta; el modo navegador no funciona sin él.
- **La ventana no recibe foco** - evita usar el mouse/teclado mientras el MCP opera la app (toma el control unos segundos).
- **Un envío no aparece** - usa `wa_read_chat` para verificarlo o repite con `dryRun: true` para inspeccionar el texto.

## Roadmap

El tablero público es la página de issues: https://github.com/Morakoku/whatsapp-mcp/issues. Los pendientes principales, agrupados:

- **Canal navegador:** envío de archivos por WhatsApp Web y descarga de media.
- **App de escritorio:** búsqueda dentro de chats y paginación de historial.
- **Compatibilidad:** i18n de la interfaz y uso del servidor en macOS/Linux (el modo app seguirá siendo Windows).
- **Publicación:** paquete npm/npx como canal principal, `.mcpb`, GitHub Pages y video tutorial.
- **Calidad y documentación:** fixtures de paridad JS↔Rust y GIF demo (mostrando `npx` en cualquier cliente).

¿Quieres ayudar? Busca un «good first issue» (hay propuestas en [docs/IDEAS-CONTRIBUCION.md](docs/IDEAS-CONTRIBUCION.md)) o comenta en un issue.

## Contribuir

¡Bienvenidas ideas, comentarios y ayuda!

- 🐞 **Reporta un problema**: abre un *issue* con qué pasó, qué esperabas y tu versión de Windows/WhatsApp.
- 💡 **Sugiere una mejora**: issues con la etiqueta de idea; cuéntanos tu caso de uso.
- 🤝 **Quieres ayudar**: comenta en un issue o manda un PR. Áreas abiertas: envío de archivos por navegador, búsqueda dentro de chats, más idiomas de interfaz, empaquetado como `.mcpb`/instalador, pruebas en otras versiones de WhatsApp.
- 🔧 **Código**: mantén el estilo existente (CommonJS en Node, PowerShell 5.1), usa mensajes de error accionables y actualiza la documentación de la herramienta que toques.

Ver [CONTRIBUTING.md](CONTRIBUTING.md) para el detalle y [CONTRIBUTORS.md](CONTRIBUTORS.md) para la lista de colaboradores.

## Licencia

[MIT](LICENSE) © Veyra Soluciones

---

*Hecho con cariño para automatizar cosas pequeñas y útiles. Beta 0.1.1 - esperamos tu feedback.*
