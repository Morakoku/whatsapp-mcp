# Contribuir a whatsapp-mcp

¡Gracias por querer ayudar! Este proyecto está en **Beta 0.1.1** y todo comentario suma.

## Formas de contribuir

1. **Reportar un problema** - abre un issue incluyendo:
   - Qué intentaste hacer y con qué herramienta (`wa_*` o `waweb_*`).
   - Qué pasó y qué esperabas.
   - Versión de Windows, de la app de WhatsApp / Edge y salida del error.
   - Evita incluir números de teléfono, mensajes privados o capturas con datos de clientes.
2. **Sugerir una mejora** - abre un issue contando tu caso de uso; las ideas con contexto real tienen prioridad.
3. **Enviar un pull request**:
   - Mantén el estilo: Node CommonJS en `mcp-server.js`, PowerShell 5.1 en `wa.ps1` y Rust estable en `rust/` (motor principal: lo nuevo va aquí).
   - No rompas la compatibilidad de las herramientas existentes (nombre, parámetros).
   - Actualiza `README.md` / `AUDIT-MCP-BEST-PRACTICES.md` si cambias la superficie MCP.
   - Verifica antes de enviar:
     ```powershell
     node --check mcp-server.js
     $t=$null; $e=$null; $null=[System.Management.Automation.Language.Parser]::ParseFile("wa.ps1",[ref]$t,[ref]$e); $e
     cargo fmt --manifest-path rust/Cargo.toml -- --check
     cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings
     cargo test --locked --manifest-path rust/Cargo.toml
     ```
   - Prueba en un equipo real con WhatsApp abierto o pestaña de WhatsApp Web y describe en el PR qué probaste.

## Debates e ideas (Discussions)

GitHub Discussions se habilitará en este repo como espacio para preguntas, ideas y mostrar lo que construyes con whatsapp-mcp. Cuando esté activo aparecerá en la barra del repositorio. Mientras tanto, usa un issue normal (y si es una idea de contribución, mira [docs/IDEAS-CONTRIBUCION.md](docs/IDEAS-CONTRIBUCION.md)).

## Áreas abiertas

- Envío de archivos por navegador (interceptar el selector nativo).
- Búsqueda dentro de chats y paginación de historial.
- Pruebas en distintas versiones de WhatsApp y Windows.
- Internacionalización (la interfaz está en español).
- Empaquetado/instalador y publicación en directorios de MCP.

## Código de conducta

Sé respetuoso, asume buena intención y ayuda a que otros aprendan. No se aceptan PRs que agreguen spam, envío masivo de mensajes ni evasión de controles de WhatsApp.
