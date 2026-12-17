# GIF demostrativo: guion y cómo grabarlo (seguro para tu privacidad)

Objetivo: un GIF de **20–30 s** para el README con tres escenas: **leer**, **enviar con seguridad (`dryRun`)** y **planificar una campaña**.

> 🔒 **Regla de oro de privacidad:** graba SOLO la ventana del agente (OpenCode, Claude, Codex…), nunca la app de WhatsApp ni tu lista de contactos. El modo navegador (`waweb_*`) trabaja en segundo plano contra una pestaña oculta, así que WhatsApp no necesita estar visible en ningún momento.
>
> Los nombres, números y mensajes que aparezcan en la grabación deben ser ficticios o difuminados. Nada de chats de clientes reales.

---

## 1. Antes de grabar (checklist)

- [ ] WhatsApp abierto (app de escritorio **o** pestaña de WhatsApp Web en Edge) pero **fuera de la región grabada** (minimizado o en otra pantalla).
- [ ] Servidor disponible con `npx -y @morakoku/whatsapp-mcp` (o `node mcp-server.js` desde el repo).
- [ ] MCP registrado en el cliente que vayas a mostrar.
- [ ] `wa-config.json` con `allowlist` limitada al contacto de prueba y `quietHours` desactivado.
- [ ] Un contacto de prueba guardado con nombre ficticio («Contacto Demo») o, mejor, **tu propio número** (chat contigo mismo) para no involucrar a nadie.
- [ ] Ventana del agente limpia: sin pestañas personales, sin notificaciones, sin tokens visibles, fuente grande y tema legible.
- [ ] Notificaciones de Windows en «no molestar».
- [ ] Región de grabación encuadrada SOLO a la ventana del agente.

---

## 2. Guion escena por escena

Duración sugerida: **intro → 0:00–0:03**, **escena 1 (leer) → 0:03–0:11**, **escena 2 (dryRun) → 0:11–0:20**, **escena 3 (campaña) → 0:20–0:28**.

### Intro - instalación (0:00–0:03)

**Visual:** terminal o archivo de configuración del cliente con:

```powershell
npx -y @morakoku/whatsapp-mcp
```

**Texto en pantalla:** «Un comando · cualquier cliente MCP» (OpenCode, Claude, Codex, Cursor…).

### Escena 1 - Leer (0:03–0:11)

**Prompt exacto:**

> Léeme los últimos 5 mensajes de @Contacto Demo y resúmeme qué me pidió.

**Herramientas que se ven ejecutar:**

```json
wa_list_chats { "limit": 20 }
wa_read_chat  { "to": "@Contacto Demo", "last": 5 }
```

**Qué debe verse:**

1. La llamada a `wa_list_chats` con la salida de texto (recorta o difumina cualquier fila que no sea el contacto demo).
2. La llamada a `wa_read_chat` y los mensajes de prueba.
3. La respuesta del agente: un resumen corto («te pidió la cotización de las gorras y el envío de la factura»).

**Texto en pantalla:** «Lee tus chats sin QR ni sesiones nuevas».

### Escena 2 - Enviar con `dryRun` (0:11–0:20)

**Prompt exacto:**

> Escríbele a @Contacto Demo: «Hola Ana, ya está lista tu factura de noviembre. ¿Te la envío por aquí?» pero muéstrame el borrador sin enviar.

**Herramienta:**

```json
wa_send_text {
  "to": "@Contacto Demo",
  "text": "Hola Ana, ya está lista tu factura de noviembre. ¿Te la envío por aquí?",
  "dryRun": true
}
```

**Qué debe verse:**

1. La llamada con `dryRun: true` resaltada.
2. La salida con el texto exacto y `DryRun: no enviado`.
3. Si quieres un cierre, repite con `confirm: true` **y otra `idempotencyKey`** (no reutilices la clave del ensayo) — pero entonces el mensaje sale de verdad: usa tu propio número.

**Texto en pantalla:** «`dryRun` primero: revisa antes de enviar».

### Escena 3 - Campaña (0:20–0:28)

**Prompt exacto:**

> Planifica una campaña de reactivación para estos 3 clientes que ya me escribieron, con cooldown de 30 días y máximo 20 al día.

**Herramienta:**

```json
wa_campaign_plan {
  "clients": [
    { "name": "Ana",  "contact": "+57 300 000 0000", "lastInboundAt": "2026-11-02T15:40:00-05:00", "lastTopic": "el pedido de las gorras" },
    { "name": "Beto", "contact": "+57 301 000 0000", "lastInboundAt": "2026-12-01T09:12:00-05:00", "lastTopic": "la cotización" },
    { "name": "Caro", "contact": "+57 302 000 0000", "lastInboundAt": "2026-12-10T18:03:00-05:00", "lastTopic": "la factura" }
  ],
  "template": "Hola {nombre}, han pasado {dias} días desde tu última consulta sobre {tema}. ¿Seguimos?",
  "cooldownDays": 30,
  "maxPerDay": 20,
  "minGapSeconds": 40,
  "maxGapSeconds": 180
}
```

**Qué debe verse:**

1. La llamada y la cola resultante (`queue`) con horarios escalonados.
2. Los rechazos (`rejected`) si alguno no cumple una regla (cooldown, opt-out…).
3. Que queda claro que **no envía nada**: solo planifica.

**Texto en pantalla:** «Campañas solo para clientes que ya te escribieron».

---

## 3. Cómo grabar el GIF

### Herramienta recomendada: ScreenToGif

1. Descárgalo de su repositorio oficial: https://github.com/NickeManarin/ScreenToGif
2. **Grabadora → Región**: encuadra SOLO la ventana del agente.
3. FPS: **10–15** basta para UI. Captura el cursor solo si ayuda.
4. Graba una escena por archivo (más fácil de recortar).
5. En el editor: borra frames de espera, recorta sobrante, acelera tramos muertos y difumina cualquier dato real con la herramienta de desenfoque.
6. Exporta el video en MP4 (H.264, 1080p).

### Alternativas

- **OBS Studio**: grabación MP4 de alta calidad (recomendada para el video final).
- **LICEcap / ScreenToGif**: GIF rápido para una vista previa ligera.

### Video vs GIF

El README usa un **video MP4** (`assets/demo.mp4`). La demo actual además se genera por código con HyperFrames desde `demo/index.html` (`npx hyperframes render`), así que se puede re-renderizar sin grabar pantalla. Si quieres un GIF ligero para chats o previews: `gifski --fps 15 --width 1000 -o demo.gif demo.mp4` (o ezgif.com), recortado a < 5 MB.

### Publicarlo

1. Guarda el video como `assets/demo.mp4` si quieres compartir la versión larga (el README usa `assets/demo.gif`; el MP4 se puede regenerar con `npx hyperframes render` desde `demo/`).
2. En `README.md` (y `README.en.md`) enlázalo:

   ```markdown
   > 🎬 **Video demostrativo:** [▶ ver demo.mp4](assets/demo.mp4)
   ```

   Si además tienes GIF, puedes incrustarlo con `![Demo](assets/demo.gif)`.
3. Revisa que se vea bien en tema claro y oscuro.

---

## 4. Problemas comunes

- **Se ve la lista de contactos:** para. Reencuadra solo el agente o minimiza WhatsApp y usa `waweb_*` (segundo plano). Vuelve a grabar: es más rápido que difuminar frame a frame.
- **La primera ejecución de `npx` tarda:** haz un arranque previo y graba con el paquete en caché.
- **La app no recibe foco:** no toques el mouse/teclado mientras corre la herramienta; si falla, reintenta con `wa_open_app`.
- **`wa_send_file` falla por el diálogo nativo:** para el GIF usa solo texto.
