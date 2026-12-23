# Campañas de reactivación de clientes (planificador)

> **Qué es:** `campaign.js` planifica una campaña de reactivación de WhatsApp **solo para clientes que ya escribieron antes**, con reglas anti-spam, copy personalizado y ritmo humano de envío. **No envía nada**: produce una cola (`queue`) que después se puede ejecutar con `whatsapp-mcp`.
>
> **Por qué así:** replicar el envío masivo de WhatsApp Business *gratis* solo es defendible si el destinatario es un cliente existente que inició la conversación. Escribir a números nuevos que nunca nos hablaron es spam (y motivo de bloqueo del número). Este módulo hace imposible planificar eso por accidente.

---

## 1. Uso rápido (CLI)

```powershell
node campaign.js plan --clients clientes.json --template "Hola {nombre}, te escribo por {tema}. Han pasado {dias} días; ¿seguimos?" --out cola.json
```

Opciones:

| Flag | Default | Qué hace |
|---|---|---|
| `--clients <archivo>` | (obligatorio) | JSON con la lista de clientes |
| `--template "<texto>"` | plantilla de ejemplo | Copy con placeholders `{nombre}`, `{tema}`, `{dias}` |
| `--out <archivo>` | — | Guarda la cola generada en JSON |
| `--cooldown-days <n>` | `30` | Días mínimos entre campañas al mismo contacto |
| `--max-per-day <n>` | `20` | Máximo de mensajes de campaña por día (cuenta los ya enviados hoy) |
| `--quiet-start <h>` / `--quiet-end <h>` | `20` / `8` | Horas de silencio (acepta `20` o `20:00`) |
| `--quiet-off` | — | Desactiva el horario de silencio |
| `--window-start <h>` | `09:00` | Inicio de la ventana diaria de envío |
| `--min-gap <s>` / `--max-gap <s>` | `40` / `180` | Segundos entre mensajes (ritmo humano) |
| `--state <archivo>` | — | Estado previo (cooldown, opt-out, últimos envíos) |
| `--save-state` | — | Guarda el estado tras planificar (requiere `--state`) |
| `--now <ISO>` | ahora | Fecha de referencia (pruebas / reproducibilidad) |
| `--seed <n>` | — | Semilla para un ritmo reproducible |

### Ejemplo de `clientes.json`

```json
[
  {
    "name": "Ana",
    "contact": "+57 300 111 2233",
    "lastInboundAt": "2026-11-02T15:40:00-05:00",
    "lastTopic": "el pedido de las gorras"
  },
  {
    "name": "Beto",
    "contact": "+57 301 444 5566",
    "lastInboundAt": "2026-12-01T09:12:00-05:00",
    "lastTopic": "la cotización",
    "optedOut": false
  },
  {
    "name": "Número frío",
    "contact": "+57 302 000 0000"
  }
]
```

- `lastInboundAt`: **cuándo escribió el cliente por última vez** (obligatorio para poder escribirle).
- `lastTopic`: último tema, para personalizar `{tema}`.
- `optedOut: true`: el cliente pidió no recibir más mensajes.

### Ejemplo de `estado.json`

```json
{
  "lastCampaignAt": "2026-12-01T14:00:00.000Z",
  "contacts": {
    "+57 300 111 2233": { "lastAt": "2026-12-01T14:05:00.000Z" }
  },
  "optOut": ["+57 301 999 8888"]
}
```

`--state estado.json --save-state` lee el estado, planifica y registra los envíos planificados: la próxima campaña respetará el cooldown de cada contacto.

---

## 2. Reglas de elegibilidad (y por qué)

Cada cliente termina en la `queue` o en `rejected` con un motivo:

| Regla | Motivo | Por qué |
|---|---|---|
| Sin `lastInboundAt` (o fecha inválida) | `sin historial entrante (sería spam)` | Nunca escribimos a números nuevos: no hay consentimiento ni conversación previa |
| `optedOut` o contacto en `state.optOut` | `opt-out` | Pedir no recibir más gana siempre; ignorarlo es ilegal en muchos países y rompe la confianza |
| Último envío de campaña al contacto hace menos de `cooldownDays` | `cooldown` | No se insiste a la misma persona; se evita quemar el contacto |
| Ya se alcanzó `maxPerDay` (incluyendo envíos de hoy en el estado) | `límite diario` | Volumen humano: menos riesgo de bloqueo y más calidad de conversación |
| Contacto repetido en la misma campaña | `duplicado en la campaña` | Un cliente nunca recibe dos mensajes en la misma campaña |
| Cliente sin `contact` | `sin contacto` | No hay destinatario |

Además:

- **Un mensaje por cliente**: aunque el JSON tenga el mismo número escrito distinto (`+57 300...` y `57300...`), se detecta como el mismo cliente.
- **Horario permitido**: los `scheduledAt` caen dentro de la ventana (`dailyWindowStart` → inicio de horas de silencio). Sin silencio configurado, la ventana va del inicio hasta medianoche.
- **Ritmo humano**: entre mensajes se espera un valor aleatorio entre `minGapSeconds` y `maxGapSeconds` (40–180 s por defecto). `--seed` lo hace reproducible.
- **Variación anti-bot**: `options.variants` (o el equivalente desde código) reemplaza la plantilla por un pool; a cada cliente se le elige una variante al azar.

### Placeholders del copy

| Placeholder | Valor |
|---|---|
| `{nombre}` | `name` del cliente (o su contacto si no hay nombre) |
| `{tema}` | `lastTopic` (o `tu última consulta` si falta) |
| `{dias}` | Días completos desde `lastInboundAt` |

---

## 3. Salida

`planCampaign({ clients, options, state, now, random })` devuelve:

```json
{
  "queue": [
    {
      "contact": "+57 300 111 2233",
      "name": "Ana",
      "text": "Hola Ana, te escribo por el pedido de las gorras. Han pasado 44 días; ¿seguimos?",
      "scheduledAt": "2026-12-16T14:00:00.000Z"
    }
  ],
  "rejected": [
    { "contact": "+57 302 000 0000", "reason": "sin historial entrante (sería spam)" }
  ],
  "stats": {
    "total": 2,
    "elegibles": 1,
    "rechazados": 1,
    "porMotivo": { "sin historial entrante (sería spam)": 1 }
  }
}
```

La función es **pura**: no toca red, ni WhatsApp, ni disco. `now` y `random` se inyectan para que las pruebas sean deterministas.

Pruebas:

```powershell
node --test tests/campaign.test.js
```

---

## 4. Integración con el MCP (`wa_campaign_plan`, ya implementada)

El servidor MCP tiene el prompt `reactivar_clientes` y la herramienta de solo lectura `wa_campaign_plan`:

```json
{
  "name": "wa_campaign_plan",
  "title": "Planificar campaña de reactivación",
  "description": "Planifica mensajes SOLO para clientes que ya escribieron antes, con cooldown, opt-out, límite diario, horario laboral y ritmo humano. No envía nada.",
  "inputSchema": {
    "type": "object",
    "properties": {
      "clients": { "type": "array", "items": { "type": "object" } },
      "template": { "type": "string" },
      "variants": { "type": "array", "items": { "type": "string" } },
      "cooldownDays": { "type": "integer", "minimum": 0 },
      "maxPerDay": { "type": "integer", "minimum": 1, "maximum": 100 },
      "quietHours": { "type": "object" },
      "minGapSeconds": { "type": "integer" },
      "maxGapSeconds": { "type": "integer" }
    },
    "required": ["clients"]
  },
  "annotations": { "readOnlyHint": true, "destructiveHint": false }
}
```

> La herramienta lee el estado desde `audit/campaign-state.json` (no lo escribe): para persistir envíos/campañas se usa el CLI `campaign.js --state ... --save-state`.

Flujo con el motor Rust:

1. El agente llama a `wa_campaign_plan` con los clientes y revisa contigo la cola y el copy. Un cliente puede llevar `photo` (ruta de la imagen): se envía con el texto como pie.
2. `wa_campaign_send` con `dryRun: true` ensaya sin enviar. Con `confirm: true` empieza la campaña y devuelve un `campaignId`.
3. Cada llamada envía un lote de 10 como máximo, respetando `scheduledAt`. Para seguir, repite con `campaignId`: nadie recibe el mensaje dos veces.
4. `wa_campaign_control` la pausa, la reanuda o la cancela, incluso a mitad de un lote.
5. `wa_campaign_report` da el resultado: enviados, omitidos y su motivo, dudosos y pendientes. Con `checkReplies: true` mira además quién respondió.

Justo antes de cada mensaje se vuelven a comprobar las reglas. Al cliente que ya no las cumple (pidió no recibir mensajes, está en cooldown…) se le omite y la campaña sigue; solo se detiene por algo que afecta a todos, como el horario de silencio. También comprueba en el chat que el cliente te escribió antes. Mientras espera su hora no bloquea otros envíos. Si `campaign-state.json` está dañado, no se envía nada.

Con el motor Node, que no tiene `wa_campaign_send`, envía cada mensaje de la cola con `waweb_send_text` o `wa_send_text`.

---

## 5. Ética y límites

- Este módulo **no replica el blast masivo**: replica el seguimiento personalizado a clientes existentes.
- No se escriben números nuevos aunque estén en una lista de compra: sería spam.
- Opt-out y cooldown son frenos duros, no advertencias.
- Volumen bajo, horario laboral y variación de copy reducen el riesgo de que WhatsApp marque el número como bot.
- El envío sigue dependiendo de la sesión del usuario en WhatsApp Web/app; nada se envía sin confirmación.
