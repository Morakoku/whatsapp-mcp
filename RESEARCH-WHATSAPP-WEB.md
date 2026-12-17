# Fase 1 - WhatsApp Web: cómo funciona y cómo se controla

Fecha: 2026-12-16 · Equipo: Windows, WhatsApp Web en Edge (misma sesión vinculada del PC, cuenta Business +57 323 603 6056).

## Cómo corre aquí

- La app de WhatsApp de escritorio de este equipo es **WhatsApp Web dentro de Edge** (`https://web.whatsapp.com`), ya vinculada. Abriendo una pestaña propia en el mismo perfil del navegador (`browse` MCP) se tiene **la misma sesión autenticada** y acceso al DOM, `localStorage`, `IndexedDB` y al service worker (`https://web.whatsapp.com/sw.js`).
- `window` está limpio: WhatsApp encapsula su cargador de módulos (`requireLazy`/`__d`) en un closure tras el arranque y borra los globales. No hay `window.Store` ni `window.Debug` (técnica anti-automatización clásica). Se comprobó: `requireLazy`, `__d`, `__r`, `__rl` = `undefined`.

## Dónde vive el estado (IndexedDB)

Bases: `model-storage`, `signal-storage`, `fts-storage`, `status-storage`, `lru-media-storage-idb`, `wawc`, `sw`, `worker-storage`…

`model-storage` (~120 stores) en este equipo: **420 chats, 19.434 mensajes, 11.199 contactos**.

| Store | Contenido | Clave |
|---|---|---|
| `chat` | Chats (id, fecha, no leídos; `name` solo en algunos) | `id` |
| `message` | Mensajes: id, tipo, remitente, destino, ack, media… | `id`; índices `internalId`, `rowId`, `messageRangeIndex`… |
| `contact` | Contactos (pushname, teléfono) | `id` |
| `message-info` | Acuses por destinatario | `[msgKey, receiverUserJid]` |
| `lid-pn-mapping` | Mapa LID ↔ número | (vacío en esta sesión) |

### Hallazgos clave

1. **Los textos de los mensajes están cifrados** en IndexedDB: el contenido vive en `msgRowOpaqueData` = `{_data, iv, _keyId, _scheme}` (AES). Solo los metadatos (id, tipo, fechas, from/to, ack, mimetype) quedan en claro. Descifrarlos exigiría extraer las claves del proceso en memoria (RE profundo) o interceptar el descifrado en caliente.
2. **Identidades LID**: 416 de 420 chats usan IDs de privacidad `…@lid` en vez del número `…@c.us`. Los nombres se resuelven en la app, no siempre en la base.
3. **localStorage** guarda claves cifradas/sesión (no texto útil).

## Qué se puede hacer y cómo (probado)

| Acción | Vía fiable | Estado |
|---|---|---|
| Leer chats/contactos/metadatos | IndexedDB vía `eval` (`wa-toolkit.js`) | ✅ probado |
| Leer texto de mensajes | DOM del chat abierto (`#main .copyable-text` con `data-pre-plain-text`) | ✅ probado |
| Abrir un chat | `browse.fill` en el buscador + `browse.press` Enter (eventos confiables) | ✅ probado |
| Escribir/enviar texto | `browse.type` en la caja "Escribir un mensaje…" + `browse.press` Enter | ✅ input probado (limpiado sin enviar) |
| Enviar archivo | NO por navegador: el `input[type=file]` no dispara el flujo (la app exige eventos confiables / chooser nativo). Se usa la app de escritorio (`wa.ps1` / windows-mcp) | ⚠️ limitado |
| Clics DOM sintéticos | NO funcionan: la app exige `isTrusted` | comprobado |

## Por qué no se usó un MCP de GitHub (Baileys/whatsmeow)

Requieren vincular un dispositivo nuevo por QR; el usuario no dispone de QR en este momento. El repo queda en `Default Project\whatsapp-mcp-ts` por si se retoma.

## Herramientas implementadas

1. `wa-toolkit.js` - inyectable con `browse eval`; expone `window.__WA`:
   `chats()`, `contacts(q)`, `messagesMeta(chatId, n)`, `domMessages(n)`, `domRows(n)`, `composeTarget()`, `ts(t)`.
2. `wa.ps1` - control de la app de escritorio por UI Automation (enviar texto/archivo), como respaldo cuando el navegador no esté disponible.

## Siguientes pasos posibles

- Envío de archivos por navegador: interceptar el chooser nativo (CDP `Page.setInterceptFileChooserDialog`) o seguir usando la app de escritorio.
- Descifrado local: extraer claves del worker (RE profundo) o hook de `crypto.subtle` si el descifrado ocurre en el hilo principal.
- Empaquetar todo como MCP propio (`wa-assistant mcp`) para que cualquier agente lo use.
