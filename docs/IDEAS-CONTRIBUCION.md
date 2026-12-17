# Ideas de contribución («good first issue»)

Propuestas listas para crear como issues en https://github.com/Morakoku/whatsapp-mcp/issues. Copia el título y el cuerpo tal cual (o adáptalos), añade la etiqueta sugerida y siéntete libre de abrir un issue por cada una.

Escala de dificultad: 🟢 buena primera contribución · 🟡 intermedia · 🔴 avanzada (pero muy bienvenida).

> Regla del repo: se trabaja sobre la app de WhatsApp ya vinculada en tu PC y con un contacto de prueba. Nada de spam ni de mensajes masivos.

---

## 1. i18n de la interfaz del servidor (ES/EN)

**Título:** i18n: respuestas y ayuda del servidor en español e inglés
**Etiquetas:** `enhancement`, `good first issue`
**Dificultad:** 🟡

**Cuerpo:**

La interfaz del agente responde en español. `i18n.js` / `rust/src/i18n.rs` ya manejan etiquetas ES/EN de la UI de WhatsApp, pero nuestros propios mensajes (`wa_help`, errores, prompts) están fijos en español.

Propuesta:
- Opción de configuración `language: "es" | "en"` en `wa-config.json` (por defecto `es`).
- Traducir `wa_help` y los mensajes de error accionables, manteniendo los códigos `WA_*` intactos (los códigos no se traducen).
- Añadir pruebas de que ambas lenguas devuelven las mismas claves.

Aceptación: con `language: "en"` el `wa_help` sale en inglés y los códigos de error no cambian; con `es` todo queda igual que hoy.

---

## 2. Búsqueda dentro de chats

**Título:** Buscar texto dentro de un chat (con paginación)
**Etiquetas:** `enhancement`, `wa_*`
**Dificultad:** 🟡

**Cuerpo:**

Hoy `wa_read_chat` / `waweb_read_chat` leen los últimos N mensajes. Falta encontrar algo dentro de una conversación larga sin leer todo.

Propuesta:
- Parámetro `query` en `wa_read_chat` (o herramienta nueva `wa_search_messages`) que filtre por texto.
- Paginación (`offset`/`before`) para recorrer el historial.
- Mismo comportamiento en el canal app y en el canal navegador; documentar las diferencias.

Aceptación: buscar «factura» en un chat de prueba devuelve los mensajes que la contienen (con su contexto) y respeta el límite `last`/`limit`.

---

## 3. Envío de archivos por el canal navegador

**Título:** `waweb_send_file`: enviar archivos por WhatsApp Web
**Etiquetas:** `enhancement`, `waweb_*`
**Dificultad:** 🔴

**Cuerpo:**

`wa_send_file` existe en el modo app, pero el canal navegador (`waweb_*`) solo envía texto.

Propuesta:
- Implementar `waweb_send_file` en CDP sobre el `input[type=file]` de WhatsApp Web (sin abrir el diálogo nativo).
- Validar ruta absoluta, tamaño máximo (100 MB, igual que en la app) y extensión.
- Documentar limitaciones (nombre del archivo, caption, timeout).

Aceptación: con un contacto de prueba, se envía un PDF pequeño y se verifica con `waweb_read_chat`; sin `confirm: true` no se envía nada.

---

## 4. Descarga de media desde los chats

**Título:** Herramienta para descargar imágenes/documentos recibidos
**Etiquetas:** `enhancement`, `privacy`
**Dificultad:** 🟡

**Cuerpo:**

Se pueden leer mensajes, pero no guardar los adjuntos que llegan.

Propuesta:
- `wa_download_media` (y, si aplica, `waweb_download_media`) con `to`, `messageId`/índice y carpeta destino.
- Sanitizar nombres, no sobrescribir archivos y respetar un tamaño máximo.
- Nunca registrar el contenido en la auditoría (solo metadatos: nombre, tamaño, ruta).

Aceptación: descargar una imagen de un chat de prueba la deja en la carpeta indicada y la bitácora no contiene el contenido del archivo.

---

## 5. Empaquetado `.mcpb` (extensión instalable)

**Título:** Generar y probar el paquete `.mcpb`
**Etiquetas:** `packaging`, `good first issue`
**Dificultad:** 🟢

**Cuerpo:**

`mcpb/manifest.json` existe, pero no hay un proceso reproducible para validar y empaquetar la extensión.

Propuesta:
- Seguir `docs/PUBLICACION.md` §6 (staging temporal, `npx @anthropic-ai/mcpb validate/pack`).
- Decidir qué motor incluye el bundle (hoy el manifest apunta al servidor JS que se distribuye por npm) y documentar la decisión.
- Probar el `.mcpb` en Claude Desktop y anotar el resultado.

Aceptación: un `.mcpb` generado instala y responde a `wa_help`; los pasos quedan documentados y reproducibles.

---

## 6. Soporte macOS / Linux

**Título:** Explorar soporte macOS/Linux (el motor Rust abre la puerta)
**Etiquetas:** `enhancement`, `platform`
**Dificultad:** 🔴

**Cuerpo:**

Hoy la automatización del modo app depende de Windows (UI Automation + PowerShell) y el canal navegador usa Edge/CDP. El servidor MCP en sí es estándar (stdio) y funciona en cualquier cliente; el modo navegador puede correr donde haya un navegador soportado.

Propuesta:
- Verificar el servidor Node en macOS/Linux con el modo navegador (Chrome/Chromium por CDP).
- Separar la capa de plataforma del modo app (rutas, shell, foco de ventana) detrás de una abstracción; el modo app seguirá siendo Windows.
- Añadir CI en `ubuntu-latest` para `npm test` y, opcionalmente, `cargo test` del motor Rust.
- Documentar qué funciona en cada sistema.

Aceptación (primera fase): el servidor arranca y responde en Linux/macOS, el modo navegador funciona con un navegador soportado y el README lo deja claro.

---

## 7. Fixtures de paridad JS ↔ Rust

**Título:** Fixtures de paridad entre el servidor JS y el motor Rust
**Etiquetas:** `testing`, `rust`, `good first issue`
**Dificultad:** 🟡

**Cuerpo:**

El servidor que se distribuye está en JS (`mcp-server.js`) y el motor Rust (`rust/`) es un port opcional. Falta una red de seguridad que detecte cuándo divergen (normalización, campañas, humanizer, i18n).

Propuesta:
- Un set de fixtures JSON (`tests/fixtures/…`) con entradas y salidas esperadas.
- Un test que las recorra en Rust y otro que las recorra en JS (mismo archivo de datos).
- Documentar las divergencias conocidas y aceptadas (p. ej., zona horaria en campañas que cruzan el cambio de hora).

Aceptación: ambos motores pasan los mismos fixtures; si uno cambia el formato de una salida, el test falla con un mensaje claro.

---

## 8. GIF demostrativo

**Título:** Grabar el GIF demo (leer, dryRun, campaña)
**Etiquetas:** `documentation`, `good first issue`
**Dificultad:** 🟢 (solo requiere Windows + WhatsApp + ScreenToGif)

**Cuerpo:**

El README tiene un marcador «GIF próximamente». El guion exacto y las herramientas están en `docs/DEMO.md`.

Propuesta:
- Grabar las 3 escenas con un contacto de prueba, arrancando con la instalación vía `npx -y @morakoku/whatsapp-mcp` en cualquier cliente (OpenCode, Claude, Codex, Cursor…).
- Difuminar datos y optimizar a < 5 MB.
- Guardar `assets/demo.mp4` y actualizar el README.
- Añadir al PR el peso final y el ancho del GIF.

Aceptación: el GIF se ve bien en el README, muestra `npx` como instalación, no muestra datos reales y pesa menos de 5 MB.
