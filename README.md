# whatsapp-mcp · Beta 0.1.1

Servidor MCP (stdio) para WhatsApp en Windows: lee chats y envía mensajes desde tu agente de IA (OpenCode, Claude, Codex, Cursor…), usando la cuenta ya vinculada en tu PC. **Sin QR.**

## Requisitos

- Windows con la app de WhatsApp de escritorio abierta y vinculada (o Edge con WhatsApp Web).
- Node.js 18+ (o compila el motor Rust en `rust/`).

## Instalar

Agrega esto a la configuración de tu agente:

```json
"whatsapp-mcp": { "command": "npx", "args": ["-y", "@morakoku/whatsapp-mcp"] }
```

O dentro del repo: `node mcp-server.js`.

## Ejemplos

- «Léeme los últimos mensajes de Ana y resúmeme qué me pidió.»
- «Contéstale que sí, pero muéstrame el borrador antes.»

## Seguridad

`dryRun` para revisar, `confirm: true` para enviar de verdad, límites por contacto y registro en `audit/`. Las campañas solо van a clientes que ya te escribieron.

## Licencia

MIT © Veyra Soluciones
