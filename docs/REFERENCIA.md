# Referencia completa - whatsapp-mcp

> Esta es la documentación detallada. Para empezar, mira el [README](../README.md).

## Motores y canales

El motor principal es `whatsapp-mcp.exe`, escrito en Rust (`rust/`): ahí llegan todas las novedades. El servidor de Node.js (`mcp-server.js`) se mantiene por compatibilidad y solo recibe correcciones de seguridad. Los dos hablan MCP estándar por stdio y comparten `wa-config.json` y `audit/`.

```
Canales
  App de escritorio (UI Automation, roba foco)  ── wa_*     ── nativo o wa.ps1
  WhatsApp Web en segundo plano (CDP)           ── waweb_*  ── CLI browse
```

Detalle de los módulos: [rust/README.md](../rust/README.md).

## Qué hace

Expone WhatsApp como herramientas MCP para que cualquier agente pueda leer chats y enviar mensajes, por dos canales:

| Canal | Cómo | ¿Roba foco? |
|---|---|---|
| **App de escritorio** (UI Automation, solo Windows) | Controla la app real de WhatsApp instalada en Windows | Sí, unos segundos |
| **Navegador en segundo plano** (CDP) | Opera una pestaña propia de WhatsApp Web en un navegador soportado | No |

## Herramientas

La lista viva, con todos los parámetros, la da `tools/list`. «Envía» significa que exige `dryRun: true` o `confirm: true`. Las marcadas con ◆ también están en el motor Node.

**Leer**

| Herramienta | Para qué |
|---|---|
| `wa_status` ◆, `wa_diagnose` | Estado de la app; diagnóstico completo, paso a paso y sin enviar |
| `wa_list_chats` ◆, `wa_search_chats` ◆, `wa_contact_lookup` | Listar y buscar chats |
| `wa_read_chat` ◆ | Leer un chat. `sinceLast: true` devuelve solo lo nuevo |
| `wa_unread_summary`, `wa_search_in_chat`, `wa_group_info` | No leídos, buscar en un chat, datos de un grupo |
| `wa_message_status` | Si un mensaje se envió, llegó o se leyó |
| `wa_transcribe` | Pasa a texto una nota de voz ya descargada (requiere [`transcribe`](#configuración)) |
| `waweb_read_chat` ◆ | Leer en segundo plano; admite `since` y `until` (AAAA-MM-DD) |
| `waweb_unanswered` | Clientes que llevan `days` días esperando respuesta |
| `waweb_status` ◆, `waweb_list_chats` ◆, `waweb_search_messages` ◆ | Estado, chats y búsqueda en segundo plano |

**Escribir**

| Herramienta | Para qué |
|---|---|
| `wa_send_text` ◆, `wa_send_file` ◆, `waweb_send_text` ◆, `waweb_send_file` ◆ | Envía texto o archivo |
| `wa_reply`, `wa_forward`, `waweb_reply` ◆ | Envía citando o reenviando. En las dos primeras, `match` elige el mensaje |
| `wa_delete_message` | Borra tu mensaje que contenga `match`. Exige `confirmDelete: true`; `dryRun` dice qué borraría y de quién es |
| `wa_schedule_add`, `wa_schedule_list`, `wa_schedule_cancel` | Mensajes programados. Salen solo si el programa sigue abierto a esa hora |

**Clientes y campañas** (ver [CAMPANAS.md](CAMPANAS.md))

| Herramienta | Para qué |
|---|---|
| `wa_client_save`, `wa_client_list` | Fichas con número, etiquetas y nota. Unen nombre y número al aplicar las reglas |
| `wa_optout_add` ◆, `wa_optout_list` ◆, `wa_optout_remove` ◆ | Lista de «no contactar». Quitar a alguien exige `confirm: true` |
| `wa_campaign_plan` ◆, `wa_campaign_send`, `wa_campaign_control`, `wa_campaign_report`, `wa_campaign_apply` | Planificar, enviar, pausar y revisar campañas |
| `wa_templates_save`, `wa_templates_list`, `wa_copy_generate` | Plantillas y borradores |

**Otras**: `wa_help` ◆, `wa_open_app` ◆, `wa_open_chat` ◆, `wa_mark_read`, `wa_download_media`, `wa_export_chat`, `wa_config_get`, `wa_config_set`, `wa_audit_tail`, `wa_idem_clear`, `wa_health`, `wa_metrics`, `wa_ui_snapshot`, `waweb_open` ◆, `waweb_mark_read` ◆, `waweb_download_media` ◆, `waweb_export_contacts` ◆.

**Si WhatsApp cambia su pantalla:** `wa_ui_snapshot` guarda la estructura de la ventana (sin mensajes ni nombres) y, la próxima vez, dice qué piezas faltan. Guarda una con `save: true` cuando todo funcione.

**«[pudo enviarse]»:** el envío se cortó o no se pudo comprobar. Cuenta como enviado y no se reintenta por otra vía; mira el chat antes de repetirlo.

**Seguridad de envío:** un envío real exige `confirm: true` (o `dryRun: true` para revisar sin enviar). Además hay cooldown por contacto, límite diario, espera mínima entre envíos, lista blanca opcional y bitácora en `audit/`.

**Ojo con `idempotencyKey`:** los resultados se conservan 24 h solo para envíos reales, pero una clave usada queda reservada 5 minutos: no reutilices la misma clave entre un ensayo y el envío real (usa claves distintas).

**Prompts y recursos MCP:** el servidor ofrece prompts (`resumir_chat`, `borrador_respuesta`, `reactivar_clientes`) y recursos con la documentación del repo. `wa_send_file` acepta archivos de hasta 100 MB y solo rutas absolutas (las UNC están bloqueadas).

## Clientes

El servidor habla MCP estándar por **stdio**, así que el mismo comando sirve en cualquier cliente: la ruta de `whatsapp-mcp.exe`, sin argumentos. Solo cambia **dónde** se declara:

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
      "command": ["C:\\whatsapp-mcp\\whatsapp-mcp.exe"],
      "enabled": true
    }
  }
}
```

**Claude Code** (terminal):

```powershell
claude mcp add whatsapp-mcp -- C:\whatsapp-mcp\whatsapp-mcp.exe
```

o en `.mcp.json`:

```json
{
  "mcpServers": {
    "whatsapp-mcp": {
      "command": "C:\\whatsapp-mcp\\whatsapp-mcp.exe"
    }
  }
}
```

**Claude Desktop** (`claude_desktop_config.json`):

```json
{
  "mcpServers": {
    "whatsapp-mcp": {
      "command": "C:\\whatsapp-mcp\\whatsapp-mcp.exe"
    }
  }
}
```

**Codex** (`~/.codex/config.toml`, en TOML):

```toml
[mcp_servers.whatsapp-mcp]
command = 'C:\whatsapp-mcp\whatsapp-mcp.exe'
```

**Cursor** (`.cursor/mcp.json`):

```json
{
  "mcpServers": {
    "whatsapp-mcp": {
      "command": "C:\\whatsapp-mcp\\whatsapp-mcp.exe"
    }
  }
}
```

Nota: `wa-config.json` y `audit/` viven junto a `wa.ps1`, que va al lado del `.exe` (o en la raíz del repo si lo compilas). `WA_ROOT` permite indicar otra carpeta, que debe contener también `wa.ps1`.

## Configuración

Copia `wa-config.example.json` como `wa-config.json` (queda ignorado por git) para ajustar:

- `allowlist`: contactos permitidos (vacía = todos)
- `allowedRoots`: carpetas desde las que se pueden enviar archivos. Vacío = Documentos, Escritorio, Descargas, Imágenes, Videos, Música y `media/`; `["*"]` = cualquiera. Las rutas de red siguen bloqueadas
- `cooldownHoursPerContact`: horas entre envíos al mismo contacto (0 = conversación normal; responder citando no espera)
- `dailyLimitPerContact`, `minSendIntervalMs`: tope diario por contacto y pausa entre envíos
- `quietHours`: horario de silencio (opcional)
- `timeouts`: límites de tiempo por canal
- `audit`: tamaño, rotación y cifrado (`encrypt`) de la bitácora. Si el cifrado falla, avisa
- `exports`: `encrypt` cifra los chats exportados con tu cuenta de Windows (se abren con `whatsapp-mcp.exe --decrypt-export <archivo>`); `keepDays` borra los que pasen de esos días (0 = nunca)
- `transcribe`: programa local para notas de voz y sus argumentos; `{file}` es el audio. Ejemplo: `["C:\\whisper\\whisper-cli.exe", "-l", "es", "-f", "{file}"]`
- `privacyMode`: la bitácora no guarda nombres, textos ni números completos
- `readOnly`: solo lectura; desaparecen las herramientas que envían, borran o cambian algo

Los cambios valen al momento, sin reiniciar. El agente no puede cambiar las reglas de envío con `wa_config_set`: edita el archivo tú. Si aun así quieres permitírselo, arranca el servidor con `WA_ALLOW_CONFIG=1`.

Variables de entorno: `WA_NO_SEND=1` (o `--no-send`) bloquea envíos y borrados reales; `WA_READ_ONLY=1` (o `--read-only`) equivale a `readOnly`; `WA_FORCE_PS=1` usa siempre PowerShell.

## Requisitos

- **Windows 10/11** con la app de WhatsApp de escritorio vinculada, para las herramientas `wa_*`.
- **Navegador soportado y CLI `browse`**, solo para las `waweb_*`.
- **Rust 1.89+**, solo para compilarlo. **Node.js 18+**, solo para el servidor de Node.

## Instalación

La instalación normal está en el [README](../README.md#instalación): descargar el zip y registrar el `.exe`.

**Con Node.js:** clona el repo y registra `node C:\ruta\al\repo\mcp-server.js`. El paquete npm `@morakoku/whatsapp-mcp` está preparado, pero todavía no publicado; instalado así, guarda sus datos en `%USERPROFILE%\.whatsapp-mcp`.

## Buenos usos

- «Léeme los mensajes de este contacto y resúmeme qué me pidieron.»
- «Envíale la factura PDF a este cliente con una nota corta.» (usa `dryRun` primero)
- «Dime qué mensajes sin leer tengo.»

**Consejos:** pasa el contacto tal como aparece en WhatsApp («@contacto» o «+57 300 000 0000»); usa `dryRun: true` para verificar el texto antes de enviar; cada envío real queda en `audit/whatsapp-mcp-audit.jsonl`; hay un mínimo de 2 s entre envíos.

## Cómo está hecho

- `rust/` - **motor principal**. Ver [rust/README.md](../rust/README.md).
- `mcp-server.js` - servidor de Node.js; solo recibe correcciones de seguridad.
- `wa.ps1` - control de la app de escritorio por UI Automation (PowerShell).
- `wa-toolkit.js` - utilidades para WhatsApp Web en el navegador (IndexedDB/DOM).
- `lib.js` - utilidades puras con pruebas unitarias.
- `campaign.js` - planificador de campañas de reactivación. Ver [CAMPANAS.md](CAMPANAS.md).
- `i18n.js` - etiquetas ES/EN de la interfaz de WhatsApp y detección de idioma.
- `tests/` - pruebas (`node --test`) y `tests/simulador/`: una ventana que imita a WhatsApp, contra la que se prueban en Windows `wa.ps1` y el `.exe` reales.

## Límites conocidos

- **El envío de archivos desde la app requiere que el diálogo nativo de archivos aparezca** (a veces tarda; timeout de 45 s). Si no aparece, usa otra herramienta de automatización de escritorio o el canal navegador.
- La lectura de texto en el navegador se hace del DOM renderizado (el contenido de IndexedDB está cifrado por WhatsApp).
- La automatización de la app de escritorio (UI Automation) requiere Windows. El servidor MCP es estándar (stdio): el agente puede correr en otro sistema, y el modo navegador funciona donde haya un navegador soportado y el CLI `browse`.

## Solución de problemas

- **«Ventana de WhatsApp no encontrada»** - abre la app con `wa_open_app` (o a mano) y reintenta.
- **«No se encontró el chat X con ese nombre exacto»** - búscalo con `wa_search_chats` y usa su nombre completo tal como aparece.
- **«El chat abierto no parece ser X»** - WhatsApp no llegó a mostrar ese chat; no se envió nada. Reintenta sin usar el teclado ni el mouse.
- **«No se envía nada: wa-config.json ilegible»** (o `wa-optout.json`) - corrige el archivo que indica el error.
- **«No se encontró la caja de mensaje»** - cierra modales/ventanas emergentes de WhatsApp y reintenta.
- **«CLI browse no encontrado»** - instala `browse` o define `BROWSE_BIN` con su ruta; el modo navegador no funciona sin él.
- **La ventana no recibe foco** - evita usar el mouse/teclado mientras el MCP opera la app.
- **Un envío no aparece** - usa `wa_read_chat` para verificarlo o repite con `dryRun: true`.

## Roadmap

El tablero público es la página de issues: https://github.com/Morakoku/whatsapp-mcp/issues. Los pendientes principales:

- **Compatibilidad:** probar con más idiomas y versiones de WhatsApp.
- **Publicación:** npm, `.mcpb` y firma del `.exe`.

¿Quieres ayudar? Busca un «good first issue» (hay propuestas en [IDEAS-CONTRIBUCION.md](IDEAS-CONTRIBUCION.md)) o comenta en un issue.
