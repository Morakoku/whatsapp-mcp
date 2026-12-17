# Auditoría del servidor JS de whatsapp-mcp contra las guías de MCP

> El servidor que se distribuye es el JS (`mcp-server.js`); `rust/` es un port opcional para desarrollo local en Windows. Este documento conserva la auditoría del servidor JS original como referencia.

Fecha: 2026-12-16 · Versión auditada: Beta 0.01 (`0.1.0-beta`)
Guías:
- MCP oficial (Tools): https://modelcontextprotocol.io/docs/concepts/tools
- "Writing effective tools for agents": https://www.anthropic.com/engineering/writing-tools-for-agents

## Checklist MCP oficial (Tools)

| Recomendación | Estado | Dónde |
|---|---|---|
| Declarar capacidad `tools` (con `listChanged`) | ✅ | `initialize` en `mcp-server.js` |
| Orden determinista de herramientas | ✅ | array `TOOLS` |
| Nombres únicos, 1-128 chars, `[A-Za-z0-9_.-]` | ✅ | `wa_open_app`, `wa_list_chats`, `wa_open_chat`, `wa_read_chat`, `wa_send_text`, `wa_send_file` |
| `title` y `description` por herramienta | ✅ | `TOOLS` |
| `inputSchema` JSON Schema válido | ✅ | cada herramienta |
| Sin parámetros: `{"type":"object","additionalProperties":false}` | ✅ | `wa_open_app`, `wa_list_chats` |
| `outputSchema` + `structuredContent` | ✅ | `OUTPUT_SCHEMA` = `{ok: boolean, output: string}`; se devuelve también el texto para compatibilidad |
| `annotations` (readOnly / destructive / idempotent / openWorld) | ✅ | lectura = `readOnlyHint`; envíos = `destructiveHint` |
| Errores de protocolo solo para peticiones inválidas | ✅ | herramienta desconocida → `-32602`; método no soportado → `-32601` |
| Errores de ejecución con `isError:true` y feedback accionable | ✅ | falta `to`/`text`/`path` o archivo inexistente → mensaje con ejemplo |
| Validar todas las entradas | ✅ | `dispatch()` valida tipos y existencia de archivo |
| Limitar frecuencia de invocaciones | ✅ | mínimo 2 s entre envíos reales (`minSendIntervalMs` de `wa-config.json`) |
| Sanear salidas | ✅ (parcial) | se devuelve texto de la app acotado a 4000 chars |
| Registrar uso para auditoría | ✅ | `audit/whatsapp-mcp-audit.jsonl` (envíos y dry-runs: hora, herramienta, destinatario, estado) |
| Humano en el bucle para operaciones sensibles | ✅ (informativo) | `destructiveHint` + opción `dryRun` en envíos |

## Checklist "Writing effective tools for agents" (Anthropic)

| Principio | Estado | Nota |
|---|---|---|
| Pocas herramientas, orientadas a flujos | ✅ | 14 herramientas con propósito claro (app + navegador + campañas + ayuda) |
| Namespacing | ✅ | prefijo `wa_` |
| Contexto significativo, no IDs crípticos | ✅ | nombres de contacto, horas, estados |
| Eficiencia de tokens (límites/paginación) | ✅ | `read.last` 1-50; `wa_list_chats` con `limit`/`offset` (máx. 100) |
| Descripciones que digan cuándo usar y qué devuelven | ✅ | en cada `description` |
| Errores que guíen la corrección | ✅ | mensajes con formato de ejemplo |
| `response_format` (concise/detailed) | ⏳ opcional | futuro si hace falta |

## Límites conocidos

- Envío de archivos: el diálogo nativo de archivos no se abre desde acciones UIA en este equipo; `wa_send_file` funciona donde el diálogo sea accesible. Alternativa probada: windows-mcp.
- Búsqueda dentro de chats y descarga de media pendientes (issues abiertos).
- La app debe estar abierta; el control toma el foco del escritorio unos segundos (propio de UI Automation).
- Pruebas en vivo (versión JS): el escritorio no se tocó durante esta actualización (usuario ausente). Re-probar `wa_list_chats` y `wa_read_chat` al reiniciar el MCP.
