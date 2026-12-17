# GIF demostrativo: guion y cómo grabarlo

Objetivo: un GIF de **20–30 s** para el README que muestre las tres cosas que mejor explican el proyecto: **leer**, **enviar con seguridad (`dryRun`)** y **planificar una campaña**, arrancando con la instalación vía `npx` en cualquier cliente MCP. Cuando esté grabado, se guarda como `assets/demo.gif` y se reemplaza el marcador «GIF próximamente» del README.

> Regla de oro: usa un **contacto de prueba** y difumina nombres, números, mensajes y cualquier dato real. Nada de chats de clientes en el GIF.

---

## 1. Antes de grabar (checklist)

- [ ] WhatsApp de escritorio abierto y vinculado; contacto de prueba con 2–3 mensajes previos.
- [ ] Servidor disponible con `npx -y @morakoku/whatsapp-mcp` (o `node mcp-server.js` desde el repo si aún no está publicado en npm).
- [ ] MCP registrado en el cliente que vayas a mostrar (OpenCode, Claude Code/Desktop, Codex, Cursor…): todos usan el mismo comando stdio.
- [ ] `wa-config.json` con `allowlist` limitada al contacto de prueba (para no enviar a nadie más por accidente).
- [ ] Ventana del cliente (OpenCode, Claude Desktop, Codex…) y de WhatsApp limpias: sin pestañas personales, sin notificaciones, sin tokens visibles.
- [ ] Escritorio ordenado, fondo neutro y zoom de interfaz legible (125–150 %).
- [ ] Notificaciones de Windows en «no molestar».

---

## 2. Guion escena por escena

Duración sugerida: **intro npx → 0:00–0:03**, **escena 1 (leer) → 0:03–0:11**, **escena 2 (dryRun) → 0:11–0:20**, **escena 3 (campaña) → 0:20–0:28**.

### Intro - instalación con npx (0:00–0:03)

**Visual:** un plano corto del archivo de configuración del cliente (o de la terminal) con:

```powershell
npx -y @morakoku/whatsapp-mcp
```

**Texto en pantalla:** «Un comando · cualquier cliente MCP» (OpenCode, Claude, Codex, Cursor…).

### Escena 1 - Leer (0:03–0:11)

**Prompt exacto (lo escribes en el agente):**

> Léeme los últimos 5 mensajes de @Contacto Demo y resúmeme qué me pidió.

**Herramientas que se ven ejecutar:**

```json
wa_list_chats { "limit": 20 }
wa_read_chat  { "to": "@Contacto Demo", "last": 5 }
```

**Qué debe verse:**

1. La llamada a `wa_list_chats` y el contacto en la lista.
2. La llamada a `wa_read_chat` y los 5 mensajes (con el contenido difuminado o de prueba).
3. La respuesta del agente: un resumen corto («te pidió la cotización de las gorras y el envío de la factura»).

**Texto en pantalla (opcional, abajo):** «Lee tus chats sin QR ni sesiones nuevas».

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
2. La salida con el texto exacto, `dryRun: true` y `sent: false` (o equivalente).
3. Que **no** aparece ningún mensaje nuevo en WhatsApp.

**Texto en pantalla:** «`dryRun` primero: revisa antes de enviar». Si quieres un cierre, repite la llamada con `confirm: true` **y otra `idempotencyKey`** para que el mensaje aparezca en WhatsApp; no reutilices la clave del ensayo.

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

1. Descárgalo de su repositorio oficial: https://github.com/NickeManarin/ScreenToGif (o su sitio oficial).
2. Abre **Grabadora → Región** y encuadra solo la zona necesaria (agente + WhatsApp), no todo el monitor.
3. FPS: **10–15** basta para UI. Activa «capturar cursor» solo si ayuda a seguir la escena.
4. Graba una escena por archivo (más fácil de recortar que un GIF largo).
5. En el editor de ScreenToGif: borra frames de espera, recorta el sobrante, difumina datos sensibles con la herramienta de desenfoque y acelera los tramos muertos.
6. Exporta a GIF con **15 fps** y ancho **900–1200 px**.

### Alternativas

- **LICEcap**: grabación rápida y directa a GIF (menos edición).
- **OBS Studio**: graba en MP4 y luego convierte a GIF (mejor calidad y control).

### Optimizar el GIF (objetivo: < 5 MB)

- Convierte el MP4 y baja de fps: `gifski --fps 15 --width 1000 -o demo.gif video.mp4` (o usa ezgif.com).
- Elimina frames repetidos y recorta los silencios del agente.
- Si pesa demasiado: reduce ancho, baja a 10 fps o acorta la escena 3.

### Publicarlo

1. Guarda el archivo como `assets/demo.gif`.
2. En `README.md` (y `README.en.md` si quieres), sustituye el marcador:

   ```markdown
   > 🎬 **GIF demostrativo: próximamente.** ...
   ```

   por:

   ```markdown
   ![Demo: leer, enviar con dryRun y planificar una campaña](assets/demo.gif)
   ```
3. Revisa que se vea bien en el tema claro y oscuro de GitHub.

---

## 4. Problemas comunes

- **La primera ejecución de `npx` tarda:** descarga el paquete. Haz un arranque previo y graba cuando ya esté en caché.
- **La app de WhatsApp no recibe foco:** no toques el mouse/teclado mientras corre la herramienta; si falla, reintenta con `wa_open_app`.
- **`wa_send_file` falla por el diálogo nativo:** para el GIF usa solo texto; el envío de archivos va aparte.
- **Se ve información real:** vuelve a grabar. Es más rápido que difuminar frame a frame.
