# Tutorial en video (3 minutos)

Guion para un video corto que presente whatsapp-mcp de punta a punta. Está pensado para grabarse en Windows con WhatsApp vinculado y el servidor instalado vía npm/npx (el motor Rust es opcional). Las tomas de pantalla se pueden reutilizar del [GIF demo](DEMO.md).

- **Duración:** 3:00 exactos.
- **Formato:** 1080p (16:9), 30 fps, MP4 (H.264) + subtítulos `.srt`.
- **Tono:** cercano, sin tecnicismos innecesarios.
- **Público:** gente que ya usa agentes (OpenCode, Claude Code…) y quiere que controlen WhatsApp.

---

## Resumen del guion

| Tiempo | Bloque | Qué se ve |
|---|---|---|
| 0:00–0:10 | Gancho | El agente leyendo un chat y respondiendo |
| 0:10–0:35 | ¿Qué es? | Diagrama de canales y motores |
| 0:35–1:00 | Requisitos e instalación | `npx`, config del cliente, `wa-config.json` |
| 1:00–1:25 | Leer | Prompt + `wa_list_chats` / `wa_read_chat` |
| 1:25–1:55 | Enviar seguro | `dryRun` y luego `confirm` |
| 1:55–2:20 | Campañas | `wa_campaign_plan` y su cola |
| 2:20–2:40 | Reglas y límites | Allowlist, cooldown, auditoría |
| 2:40–3:00 | Cierre | Repo, issues, beta |

---

## 0:00–0:10 · Gancho

**Visual:** pantalla partida a la mitad: a la izquierda el agente (OpenCode) y a la derecha WhatsApp de escritorio. Se ve cómo aparece un mensaje nuevo tras una llamada.

**Narración:**

> «¿Y si tu agente pudiera leer y escribir en el WhatsApp que ya tienes abierto? Sin QR, sin otra sesión. Esto es whatsapp-mcp.»

**Texto en pantalla:** `whatsapp-mcp · Beta 0.1.1`.

---

## 0:10–0:35 · ¿Qué es?

**Visual:** el diagrama de canales y motores del README:

```
App de escritorio (UI Automation, Windows)  ── wa_*
WhatsApp Web en segundo plano (CDP)          ── waweb_*
Servidor: MCP estándar (stdio, npm) · motor Rust opcional en rust/
```

**Narración:**

> «whatsapp-mcp es un servidor MCP estándar: expone WhatsApp como herramientas para tu agente y funciona igual en OpenCode, Claude, Codex, Cursor o cualquier cliente que hable MCP. Hay dos canales: la app de escritorio de Windows, que controla por UI Automation y toma el foco unos segundos; y WhatsApp Web, que va en segundo plano por CDP y no te roba el foco. Se instala con npx y, si desarrollas en Windows, hay además un motor Rust opcional.»

**Texto en pantalla:** `2 canales · 14 herramientas · stdio estándar`.

---

## 0:35–1:00 · Requisitos e instalación

**Visual:** terminal y editor de configuración.

1. `npx -y @morakoku/whatsapp-mcp`
2. Configuración del cliente (ejemplo `opencode.json`, o el archivo de Claude/Codex/Cursor).
3. `wa-config.example.json` → `wa-config.json`.

**Narración:**

> «Se instala con un comando: npx y el paquete. Lo registras en tu cliente MCP; el mismo comando sirve en OpenCode, Claude Desktop, Codex o Cursor, solo cambia el archivo de configuración. Para el modo app necesitas Windows 10 u 11 con WhatsApp vinculado. Por último, copias la configuración de ejemplo y ajustas allowlist y límites.»

**Texto en pantalla:** `npx -y @morakoku/whatsapp-mcp`.

---

## 1:00–1:25 · Leer

**Visual:** el agente con el prompt y la llamada a herramientas.

**Prompt (se escribe en pantalla):**

> Léeme los últimos 5 mensajes de @Contacto Demo y resúmeme qué me pidió.

**Narración:**

> «Lo más simple: pedirle que lea. El agente busca el chat, lee los últimos mensajes y resume. Tú ves la llamada a `wa_read_chat` y la respuesta. Ningún mensaje sale de tu equipo.»

**Texto en pantalla:** `wa_list_chats · wa_read_chat`.

---

## 1:25–1:55 · Enviar seguro

**Visual:** primero `dryRun`, luego `confirm: true`.

**Prompt:**

> Escríbele a @Contacto Demo: «Hola Ana, ya está lista tu factura de noviembre. ¿Te la envío por aquí?» pero muéstrame el borrador sin enviar.

**Narración:**

> «Para enviar hay dos pasos. Primero `dryRun`: el agente prepara el texto exacto y no manda nada; lo revisas. Cuando está bien, se repite con `confirm: true` y una `idempotencyKey` distinta, y el mensaje aparece en WhatsApp. Cada envío real queda en la bitácora de auditoría.»

**Texto en pantalla:** `dryRun` → revisar → `confirm: true` (con clave nueva).

---

## 1:55–2:20 · Campañas

**Visual:** la llamada a `wa_campaign_plan` y la cola resultante.

**Prompt:**

> Planifica una campaña de reactivación para estos 3 clientes que ya me escribieron, con cooldown de 30 días y máximo 20 al día.

**Narración:**

> «Para reactivar clientes hay `wa_campaign_plan`. Le pasas los clientes que ya te escribieron, una plantilla y tus límites, y devuelve una cola con horarios escalonados. No envía nada: solo planifica. Y rechaza números fríos, opt-outs, contactos en cooldown o duplicados.»

**Texto en pantalla:** `wa_campaign_plan · no envía` y `queue` / `rejected`.

---

## 2:20–2:40 · Reglas y límites

**Visual:** `wa-config.json` y la carpeta `audit/`.

**Narración:**

> «Las reglas están de tu lado: allowlist opcional, cooldown por contacto, límite diario, espera mínima entre envíos, horario de silencio y bitácora en `audit/`. Nada de envío masivo: el modo campaña está pensado solo para clientes que ya iniciaron la conversación.»

**Texto en pantalla:** `allowlist · cooldown · límite diario · auditoría`.

---

## 2:40–3:00 · Cierre

**Visual:** README con el banner, enlace al repo y a issues.

**Narración:**

> «Es la Beta 0.1.1: si algo falla, cuéntamelo en un issue. El repo es Morakoku slash whatsapp-mcp, la licencia es MIT y hay un montón de ideas para contribuir. ¡Gracias por ver!»

**Texto en pantalla:**

```
github.com/Morakoku/whatsapp-mcp
MIT · Beta 0.1.1 · issues bienvenidos
```

---

## Producción (notas rápidas)

- **Grabación:** OBS Studio a 1080p30; captura de ventana, no de todo el monitor.
- **Audio:** micrófono con viento bajado y limitador; música suave de fondo al 10–15 %.
- **Edición:** corta los silencios del agente (o acelera x2 con un rótulo «acelerado»).
- **Privacidad:** contacto de prueba, números y nombres ficticios, notificaciones desactivadas. Revisa los frames antes de subir.
- **Subtítulos:** genera el `.srt` con la narración de este guion y revísalo a mano.
- **Miniatura:** el banner + «WhatsApp en tu agente, sin QR».
- **Dónde subirlo:** YouTube (público o no listado) y enlazarlo desde el README cuando exista.
