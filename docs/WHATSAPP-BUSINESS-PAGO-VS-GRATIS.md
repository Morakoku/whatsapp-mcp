# WhatsApp Business: qué se paga y qué podemos replicar gratis

> **Fecha del informe:** 16 de diciembre de 2026
> **Ámbito:** cuenta **WhatsApp Business (app gratis)** del cliente, operada con nuestro `whatsapp-mcp` (UI Automation sobre la app de escritorio de Windows + pestaña de WhatsApp Web vía CDP/Playwright).
> **Método:** investigación pública en web (Meta, WhatsApp Help Center, documentación para desarrolladores y comparativas de proveedores). No se tocó el escritorio ni archivos fuera de este documento.
> **Aviso:** los precios y límites de Meta cambian por trimestre. Las cifras marcadas como "reportado" provienen de fuentes secundarias; las oficiales llevan enlace a Meta/WhatsApp.

---

## 1. Resumen ejecutivo

- **La app WhatsApp Business es gratis.** Los cobros reales llegan por cuatro vías: (1) la **WhatsApp Business Platform / Cloud API**, que cobra **por mensaje entregado**; (2) los **business broadcasts** dentro de la app; (3) las **suscripciones Meta Verified / Meta One** (y el antiguo "WhatsApp Business Premium"); y (4) **extras** como anuncios, pagos y comisiones de proveedores (BSP).
- Desde el **1 de julio de 2025** la API cobra por mensaje, no por conversación. Desde el **1 de octubre de 2026** también se cobran los **mensajes de servicio** pasadas **1.000 unidades gratis al mes** por número, y los **utility enviados dentro de la ventana de 24 h**.
- **Sí se pueden replicar gratis** con automatización propia: respuestas automáticas con IA, plantillas propias, colas de envío, bandeja compartida/asignación, etiquetas y segmentos, analítica local, menús interactivos emulados, catálogo, links de pago, formularios web, recordatorios y seguimientos.
- **No se pueden replicar**: la insignia verificada / Official Business Account (green/blue tick), los webhooks y la calidad de entrega oficiales, el throughput y los límites de escala, la aprobación de plantillas, la ventana de "free entry point" de anuncios, los pagos nativos y el cumplimiento de las políticas de Meta.
- **El mayor riesgo:** automatizar fuera de la API oficial puede violar los términos de WhatsApp y provocar restricción o ban del número del cliente. Hay que operar con opt-in, volumen humano y frenos de seguridad.

---

## 2. Modelo de precios vigente de la WhatsApp Business Platform (2026)

### 2.1 Cómo cobra Meta

Fuente oficial: [Pricing on the WhatsApp Business Platform](https://developers.facebook.com/docs/whatsapp/pricing/updates-to-pricing) y [Business Platform Pricing](https://whatsappbusiness.com/products/platform-pricing/).

- **Cobro por mensaje entregado** (no por mensaje enviado), desde el 1 de julio de 2025.
- **Solo se cobran mensajes de empresa a usuario.** Los mensajes del usuario a la empresa son gratis.
- La tarifa depende de **dos variables**: la **categoría** del mensaje y el **mercado** (código de país del destinatario). Hay 47 mercados y 16 divisas en la tarifa de 2026.
- **5 categorías** desde el 1 de julio de 2026: marketing, utility, authentication, service y **Meta Business Agent**.
- **Plantillas (templates):** son la única forma de iniciar conversación fuera de la ventana de 24 h. Se dividen en marketing, utility y authentication. Su creación y aprobación son gratis; se paga la entrega.
- **Mensajes libres (no-plantilla):** solo dentro de la **ventana de servicio de 24 h**, que se abre/reinicia con cada mensaje del usuario.
- **Mensajes gratis:**
  - Todos los mensajes dentro de la **ventana de punto de entrada gratis (FEP)**, cuando el usuario llega desde un anuncio click-to-WhatsApp o un botón CTA de página de Facebook (hasta 7 días según la documentación para desarrolladores; antes 72 h).
  - **1.000 mensajes de servicio gratis al mes** por número de teléfono de negocio (se resetan cada mes, no se acumulan).
- **Tramos de volumen:** solo para utility y authentication; cuanto más se envía en un mercado-categoría, menor es la tarifa de los mensajes siguientes.
- **Ventana de servicio:** 24 h desde el último mensaje o llamada del usuario. Fuera de ella, solo plantillas.
- **Meta Business Agent:** se cobra por tokens: **2,00 USD por 1 millón de tokens**; un mensaje típico consume 20.000–25.000 tokens, es decir, **~4–5 centavos USD por mensaje**.
- **Llamadas:** las iniciadas por el usuario son gratis; las iniciadas por la empresa se cobran por duración, país y tramo.
- **Marketing Messages API:** permite fijar un precio máximo por mensaje.

### 2.2 Cambios del 1 de octubre de 2026 (importante)

- **Mensajes de servicio:** vuelven a cobrarse tras el tramo gratis de 1.000/mes.
- **Mensajes utility dentro de la ventana de 24 h:** vuelven a cobrarse.
- **Nuevas tarifas authentication-international** en 9 mercados adicionales.

### 2.3 Tarifas de referencia (USD, lista del 1 oct 2026)

Cifras indicativas recopiladas de la tabla pública de [Wapzen](https://wapzen.io/blog/is-whatsapp-business-free) y la tarifa oficial. Varían por categoría exacta, país y tramo; consultar la tarjeta vigente antes de presupuestar.

| Mercado | Marketing | Utility / Servicio (referencia) |
|---|---:|---:|
| India | $0,0118 | $0,0014 |
| EE. UU. / Canadá | $0,0250 | $0,0034 |
| Reino Unido | $0,0635 | $0,0220 |
| Brasil | $0,0625 | $0,0068 |
| México | $0,0397 | $0,0085 |
| Indonesia | $0,0411 | $0,0250 |

> Las tarifas de authentication y authentication-international no coinciden necesariamente con las de utility/servicio. Los mensajes de marketing a números de EE. UU. actualmente no se entregan, según la guía de límites de BlueMarlin.

### 2.4 Qué extras se pagan además del mensaje

| Extra | Quién lo cobra | Modelo |
|---|---|---|
| Meta Verified for Business (app) | Meta | Suscripción mensual; precio no publicado, mostrado en la app |
| Meta One (planes de negocio) | Meta | Desde $14,99/mes (Essential); $49,99 (Advanced); $149 (Expert); $499 (Max) |
| Business broadcasts | Meta | Por mensaje entregado, según país del destinatario; en Brasil, p. ej., R$0,3217 antes de impuestos (reportado) |
| "WhatsApp Business Premium" (plan antiguo de la app) | Meta | ~$5–10/mes reportado; incluye web propia, 10 dispositivos, asignación de chats, analítica básica |
| Anuncios click-to-WhatsApp | Meta Ads | Presupuesto publicitario |
| Pagos en el chat (WhatsApp Pay) | Meta + procesador | Comisión del procesador: 0% UPI en India, ~0,99% PIX en Brasil, 1,8–2,5% tarjeta vía BSP (reportado) |
| Proveedor/BSP de la API | Terceros | Plan mensual o markup por mensaje, además de Meta |
| Verificación de negocio, display name, OBA | Meta | Gratis, pero solo en la API y sujeto a aprobación |

---

## 3. App gratis vs Plataforma/API de pago

| Capacidad | WhatsApp Business App (gratis) | WhatsApp Business Platform / API (pago) |
|---|---|---|
| Perfil comercial | Sí (nombre, descripción, dirección, horario, web, 3 categorías) | Sí |
| Catálogo | Sí (10 fotos/videos por ítem; sin máximo publicado) | Sí |
| Etiquetas / listas | 20 | Vía herramientas de terceros |
| Respuestas rápidas / plantillas | 50 quick replies | Plantillas aprobadas (250 por cuenta; hasta 6.000 con negocio verificado) |
| Mensajes automáticos | Saludo y ausencia | Bots propios vía webhooks |
| Difusión | Listas gratis de 256 contactos; business broadcasts pagas | Plantillas a contactos con opt-in, con límites |
| Dispositivos/usuarios | Teléfono + 4 dispositivos vinculados; hasta 10 con suscripción | Usuarios ilimitados según el proveedor |
| Grupos | 1.024 miembros | Grupos API: 8 participantes, solo cuentas oficiales |
| Llamadas | Gratis desde la app | Calling API: las iniciadas por la empresa se cobran |
| Verificación | Meta Verified (paga) | OBA/insignia (gratis, con requisitos) |
| Mensajería proactiva | A cualquier número, sin plantilla, con riesgo de bloqueo/ban | Solo plantillas fuera de la ventana de 24 h |
| Escalado | Limitado por la cuenta y el anti-spam | Límites de 250 a ilimitado por cartera |
| Webhooks / CRM | No nativo | Sí |
| Pagos nativos | Links de pago | WhatsApp Pay en países soportados |

---

## 4. Evaluación: cada función de pago, ¿replicable gratis?

Leyenda: **Sí** = replicable con automatización; **Parcial** = se puede hacer algo equivalente con limitaciones claras; **No** = no replicable (lo emite Meta o depende de su infraestructura).

### 4.1 Cobros de la Plataforma / API

| Función | Quién la cobra | Precio / modelo | ¿Gratis? | Cómo replicarlo | Limitaciones |
|---|---|---|---|---|---|
| Plantilla de **marketing** | Meta | Por mensaje entregado, tarifa marketing del mercado | **Parcial** | Enviar texto/media 1:1 o por lista de difusión desde la app/escritorio/Web, con plantillas propias y variables | Solo a contactos con opt-in; sin aprobación de Meta; listas de 256 y solo a quienes guardaron el número; riesgo de ban por spam |
| Plantilla **utility** (pedido, cita, recordatorio) | Meta | Por mensaje entregado, tarifa utility | **Sí** | Recordatorios y confirmaciones automatizadas desde la app, con secuencia y plantilla propia | Sin garantía de entrega ni webhook oficial; depende de que la app esté online; sin tramos de volumen |
| Plantilla **authentication** (OTP) | Meta | Por mensaje entregado, tarifa authentication (más caras en algunos mercados) | **Parcial** | Enviar el código por chat desde la automatización | No es un canal fiable para OTP (latencia, bloqueos, seguridad); para OTP real conviene API/SMS |
| **Servicio** después de 1.000/mes | Meta | Por mensaje entregado, tarifa servicio | **Sí** | Responder desde la app: la app no cobra por mensaje | Sin escala oficial; el número puede restringirse si se envía en exceso |
| Respuesta libre dentro de **24 h** | Meta | Categoría servicio (1.000 gratis/mes) | **Sí** | Responder en la ventana, idealmente en segundos, con IA o humano | La app no tiene webhook; hay que leer la UI |
| **Meta Business Agent** | Meta | $2 USD / 1M tokens, ~4–5 ¢/mensaje | **Sí** | Nuestro propio agente LLM conectado al MCP: leer entrante, responder con contexto y escalar a humano | Sin SLA de Meta; consume tokens del LLM del cliente; hay que mantener sesión online |
| **Llamadas iniciadas por la empresa** | Meta | Por duración, país y tramo | **Parcial** | Llamar desde la app/escritorio | Una sola llamada por sesión; no hay API de llamadas en la app; contestador/IA de voz es limitado |
| **Insignia verde/azul (OBA)** | Meta | Gratis, pero solo API | **No** | Nada. Alternativa: perfil completo, nombre consistente, sitio y presencia pública | No se compra ni se automatiza; requiere API, verificación y 30 días |
| **Display name / verificación de negocio** | Meta | Gratis | **No** | Mantener nombre y perfil consistentes | El proceso es de Meta y aplica a la API |
| **Multiusuario / bandeja compartida** | Meta / BSP | Plan del proveedor o suscripción | **Parcial** | Varias sesiones (escritorio + Web + dispositivos) y una capa propia de asignación en base de datos | La app gratis limita a 4 dispositivos + teléfono; todos ven todos los chats; sin roles |
| **Webhooks / eventos** | BSP | Incluido o cobrado | **Parcial** | Polling de la UI/CDP + log local (enviado, entregado, leído, entrante) | Latencia y fragilidad de la UI; sin calidad de entrega oficial |
| **Botones, listas y Flows** | Meta | Por mensaje | **Parcial** | Menús de texto "1/2/3", envío de ítems del catálogo, polls, o link a un formulario web propio | No hay botones nativos fuera de la API; peor UX |
| **Grupos API** | Meta | Por mensaje | **No aplica** | Usar grupos normales de la app (1.024) | La API solo permite 8 y requiere OBA |
| **Marketing Messages API con precio máximo** | Meta | Por mensaje | **No** | No hay equivalente: la app no tiene subasta ni precio máximo | Es una palanca de coste de la API |

### 4.2 Extras de la app y suscripciones

| Función | Quién la cobra | Precio / modelo | ¿Gratis? | Cómo replicarlo | Limitaciones |
|---|---|---|---|---|---|
| **Business broadcasts** | Meta | Por mensaje entregado, según país; revisión previa | **Parcial** | Listas de difusión gratis (256/list, solo contactos que guardaron tu número) o cola de envíos 1:1 desde el MCP | La lista gratis no llega a quien no te guardó; se está desplegando un tope de ~35 mensajes de difusión gratis al mes; los envíos 1:1 masivos arriesgan ban |
| **Meta Verified for Business** | Meta | Suscripción; precio en la app; planes Standard/Plus/Premium/Max | **No** | Nada: es una insignia emitida por Meta | Alternativa: perfil completo y consistente; la insignia no mejora entregabilidad |
| **Meta One business** | Meta | Desde $14,99/mes; $49,99; $149; $499 | **Parcial** | El agente IA y la bandeja propia cubren gran parte del valor; la insignia y los dispositivos extra no | No incluye la insignia verificada ni el "agente oficial" de Meta |
| **WhatsApp Business Premium** (antiguo) | Meta | ~$5–10/mes reportado | **Parcial** | Página web propia + link corto; sesiones múltiples; asignación propia; analytics local | No hay insignia ni dispositivos oficiales extra; disponibilidad por país |
| **Multi-agent / asignación de chats** | Incluido en Premium/Verified | Suscripción | **Parcial** | Base de datos de chats + reglas de asignación + notificaciones al agente; cada agente en su sesión | Sin roles nativos; todos los dispositivos ven todos los chats |
| **Dispositivos vinculados extra** | Meta (planes) | Suscripción | **Parcial** | Abrir escritorio + Web + teléfono; sesiones adicionales solo si Meta las permite | La app gratis permite 4; forzar más puede cerrar sesiones o violar términos |
| **Anuncios click-to-WhatsApp** | Meta Ads | Presupuesto de anuncios | **No** (es publicidad) | Crecimiento orgánico, link wa.me, QR, catálogo, estado y canales | Sin anuncio no hay ventana FEP gratis; el alcance es mucho menor |
| **WhatsApp Pay / pagos en chat** | Meta + procesador | Comisión del procesador | **Parcial** | Enviar link de pago (Stripe, Mercado Pago, etc.) y confirmar el pedido en el chat | No es pago nativo; requiere integración externa y conciliación |
| **Catálogo, etiquetas, respuestas rápidas, saludo/ausencia** | Meta | Gratis | **Sí** (ya gratis) | Automatizar su gestión desde el MCP | Límites: 20 etiquetas, 50 respuestas, 10 media por ítem |
| **WhatsApp Plus** (consumidor) | Meta | $2,99/mes | **No aplica al negocio** | No se replica: es personalización de la app personal | No afecta a la operación del negocio |

---

## 5. Cómo lo replicaríamos con nuestro MCP

### 5.1 Arquitectura propuesta

```
WhatsApp Business (teléfono)
        │
        ├── App de escritorio Windows ── UI Automation ──┐
        └── WhatsApp Web (pestaña) ── CDP/Playwright ────┤
                                                         ▼
                                             whatsapp-mcp (tools)
                                                         │
                             ┌───────────────────────────┼───────────────────────────┐
                             ▼                           ▼                           ▼
                       Cola de envíos              Base de datos               Motor de IA
                       (rate-limit,                 (contactos, opt-in,         (respuestas,
                        reintentos,                  mensajes, etiquetas,        resúmenes,
                        horarios)                    asignaciones, eventos)      clasificación)
                                                         │
                                                         ▼
                                             Panel / bandeja compartida
```

### 5.2 Herramientas a agregar al MCP (nombres propuestos)

| Tool | Qué hace | Reemplaza a | Límite |
|---|---|---|---|
| `wa_contacts_upsert` | Alta/edición de contactos con estado de opt-in y consentimiento | CRM de la API | Sin verificación oficial de opt-in |
| `wa_send` | Enviar texto, media, catálogo, ubicación, contacto; idempotente | API de envío | Depende de la UI; sin garantía de entrega |
| `wa_send_queue` | Programar, encolar, reintentar y espaciar envíos | Marketing/utility templates | Sin tramos de volumen ni ventana oficial |
| `wa_templates` | CRUD de plantillas propias con variables | Plantillas aprobadas de Meta | Sin aprobación de Meta; riesgo de spam |
| `wa_broadcast_lists` | Crear/gestionar listas y segmentos | Business broadcasts | 256 por lista; solo quienes guardaron el número |
| `wa_labels` | Leer/aplicar etiquetas o listas | Etiquetas de la app | 20 etiquetas |
| `wa_inbox` | Listar chats, leer mensajes, marcar leído, asignar | Bandeja compartida | Sin roles; todos ven todo |
| `wa_events` | Log de entrantes, enviados, entregados y leídos observados | Webhooks | Latencia y fragilidad |
| `wa_agent_reply` | Hook para que el agente IA redacte/responda | Meta Business Agent | Coste del LLM propio |
| `wa_media` | Descargar/adjuntar imágenes, audio, documentos | Media API | Límites de tamaño de la app |
| `wa_catalog` | Consultar/enviar ítems del catálogo | Commerce de la API | Sin carrito programático |
| `wa_payment_link` | Generar link de pago y registrar el pedido | WhatsApp Pay | Depende del proveedor de pagos |
| `wa_form_link` | Enviar link a formulario/Flow propio | Flows | Salida del chat |
| `wa_session_health` | Estado de sesión, QR, dispositivo, reconexión | Gestión de números API | El teléfono debe usarse cada 14 días |
| `wa_analytics` | Métricas locales: tiempos de respuesta, embudo, volumen | Analytics de BSP | Solo lo observado en la UI |

### 5.3 Límites estructurales frente a la API oficial

1. **Cumplimiento:** los términos de WhatsApp Business y la Business Messaging Policy restringen la automatización no autorizada y el envío masivo. Un número puede ser restringido o baneado.
2. **Escala:** la API permite de 250 a ilimitadas personas nuevas por 24 h, 80 mensajes/s y múltiples números; la app no publica límites pero el anti-spam es agresivo.
3. **Entrega y calidad:** sin webhooks, sin estado de calidad, sin reintentos oficiales ni confirmación de entrega fiable.
4. **Plantillas:** sin aprobación previa, pero también sin la infraestructura de categorías, pausas y control de calidad de Meta.
5. **Disponibilidad:** la sesión depende de que el teléfono tenga internet y se use al menos cada 14 días; la UI puede cambiar sin aviso.
6. **Confianza:** sin insignia verificada ni OBA; la ventana FEP de anuncios no existe.
7. **Pagos y comercio:** no hay pago nativo ni carrito programático; solo links y confirmación manual o semiautomática.

### 5.4 Reglas de operación recomendadas

- Enviar **solo a contactos con opt-in documentado**; guardar el consentimiento en la base de datos.
- **Ritmo humano:** pocos mensajes por minuto, variación de texto, pausas, horarios de oficina.
- **Paradas de seguridad:** si hay bloqueos, reportes o respuestas negativas, detener la secuencia y alertar.
- **No escribir a números que no hayan iniciado conversación** (o hacerlo de forma excepcional y manual).
- **Warm-up** gradual en números nuevos.
- **Mantener la API oficial como plan B** para campañas grandes o cuando el cliente necesite cumplimiento formal.

---

## 6. Las 10 réplicas más prometedoras (priorizadas)

Criterio: impacto para el cliente, viabilidad con lo que ya tenemos y riesgo para el número. 1 = mayor prioridad.

| # | Réplica | Sustituye a | Impacto | Esfuerzo | Riesgo | Por qué |
|---:|---|---|---|---|---|---|
| 1 | **Agente IA de respuesta 24/7** | Meta Business Agent, bots de BSP | Alto | Medio | Bajo (solo responde entrantes) | Es el mayor valor con el menor riesgo: responder a quien ya escribió no es spam |
| 2 | **Bandeja compartida + asignación** | Multi-agent, Premium, BSP | Alto | Medio | Medio | Ordena el trabajo del equipo sin pagar 10 dispositivos |
| 3 | **Motor de plantillas y variables** | Templates de la API | Alto | Bajo | Medio | Reutiliza snippets, campos de pedido, nombres y estados |
| 4 | **Secuencias de recordatorio y seguimiento** | Utility templates | Alto | Medio | Medio | Citas, pedidos, pagos y recompra son casos recurrentes |
| 5 | **Cola de envíos programados con rate-limit** | Marketing templates | Alto | Medio | Medio-alto | Permite campañas pequeñas con control de ritmo |
| 6 | **CRM ligero + etiquetas/segmentos** | CRM de BSP | Medio-alto | Bajo | Bajo | 20 etiquetas + base propia = segmentación útil |
| 7 | **Analítica de conversaciones y embudo** | Analytics de pago | Medio | Bajo | Bajo | Todo lo que ocurre en la UI se puede registrar localmente |
| 8 | **Catálogo, presupuestos y pedidos en chat** | Commerce / catálogo API | Medio | Medio | Bajo | El catálogo ya es gratis en la app; solo falta automatizar consultas |
| 9 | **Link de pago + confirmación de pedido** | WhatsApp Pay | Medio | Bajo | Bajo | Se resuelve con Stripe/Mercado Pago y un mensaje de confirmación |
| 10 | **Landing propia + link corto/QR** | WhatsApp Business Premium (web propia) | Bajo-medio | Bajo | Bajo | Trivial de construir y mejora la captación |

**Menciones honorables:** menú interactivo emulado (botones/listas), estados y canales automáticos, resumen diario de conversaciones, multi-sesión controlada (frágil y con riesgo de términos).

---

## 7. Lo que no conviene replicar

| Función | Motivo |
|---|---|
| Insignia verificada / OBA (green/blue tick) | Solo Meta la emite; comprarla o falsificarla es inviable y engañoso |
| Webhooks, quality rating y delivery status oficiales | Dependen de la infraestructura de Meta |
| Escala masiva y throughput | La API existe justamente para eso; la app no está diseñada |
| Aprobación y categorización de plantillas | Proceso interno de Meta; sin él, el riesgo de spam recae en nosotros |
| Ventana FEP de anuncios | Requiere anuncios de pago en Meta |
| Pagos nativos y carrito | Requieren integración oficial en países soportados |
| Verificación de negocio / display name | Proceso de Meta, aunque sea gratis |

---

## 8. Fuentes

Consultadas el 16 de diciembre de 2026.

**Oficiales de Meta / WhatsApp**
- [Pricing on the WhatsApp Business Platform (actualización 1 oct 2026)](https://developers.facebook.com/docs/whatsapp/pricing/updates-to-pricing)
- [WhatsApp Business Platform Pricing](https://whatsappbusiness.com/products/platform-pricing/)
- [Introducing Meta One (Meta Newsroom, 15 sep 2026)](https://about.fb.com/news/2026/09/introducing-meta-one-subscription-service-more-features-ai/)
- [About Meta Verified for Business on WhatsApp](https://faq.whatsapp.com/3872729742954601/)
- [About pricing for business broadcasts](https://faq.whatsapp.com/1356785542323967)
- [How to create and send a business broadcast](https://faq.whatsapp.com/1711086883148106)
- [About linked devices on the WhatsApp Business app](https://faq.whatsapp.com/647349420360876/)
- [About multi-agent](https://faq.whatsapp.com/395911122612120/)
- [Official business accounts (Meta for Developers)](https://developers.facebook.com/documentation/business-messaging/whatsapp/official-business-accounts)
- [Messaging limits (Meta for Developers)](https://developers.facebook.com/documentation/business-messaging/whatsapp/messaging-limits)
- [WhatsApp Business Messaging Policy](https://business.whatsapp.com/policy)
- [WhatsApp Business Terms of Service](https://www.whatsapp.com/legal/business-terms/)

**Secundarias / comparativas (verificadas contra las oficiales cuando fue posible)**
- [AeroChat: WhatsApp Business Premium and Paid Features](https://aerochat.ai/whatsapp/guides/business-premium-paid-features)
- [Wapzen: Is WhatsApp Business free? Price, Premium & Meta One (2026)](https://wapzen.io/blog/is-whatsapp-business-free)
- [WavesFlo: WhatsApp Business app features in 2026](https://wavesflo.com/blog/whatsapp-business-app-features)
- [BlueMarlin: WhatsApp Business limits, app and API](https://bluemarlinchat.com/guides/whatsapp-limits)
- [Voice360: WhatsApp Business App vs Platform](https://voice360.app/resources/whatsapp-business-app-vs-whatsapp-business-platform-what-you-are-actually-buying/)
- [OmniChannels: WhatsApp Green Tick in 2026](https://omnichannels.ai/blog/whatsapp-green-tick-official-business-account)
- [SleekFlow: Complete Guide to WhatsApp Business Premium](https://sleekflow.io/en-gb/blog/whatsapp-business-premium)
- [WA Creator: WhatsApp Payments guide](https://wa-creator.com/en/articles/whatsapp-payments-guide)
