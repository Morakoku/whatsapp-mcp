# whatsapp-mcp · Beta 0.1.1

[![CI](https://github.com/Morakoku/whatsapp-mcp/actions/workflows/ci.yml/badge.svg)](https://github.com/Morakoku/whatsapp-mcp/actions/workflows/ci.yml)
[![Licencia: MIT](https://img.shields.io/badge/licencia-MIT-green.svg)](LICENSE)
[![Beta 0.1.1](https://img.shields.io/badge/versi%C3%B3n-Beta%200.1.1-orange.svg)](CHANGELOG.md)

<img src="assets/banner.svg" alt="whatsapp-mcp" width="100%">

**Dale a tu IA el poder de leer y escribir en tu WhatsApp.**

Sin QR, sin cuentas nuevas: usa el WhatsApp que ya tienes abierto en tu PC (misma sesión). Funciona con cualquier agente que hable MCP: OpenCode, Claude, Codex, Cursor…

![Demo de whatsapp-mcp](assets/demo.gif)

## Qué puedes pedirle

- 📖 **Leer:** «Léeme los últimos mensajes de Ana y resúmeme qué me pidió.»
- ✍️ **Enviar:** «Contéstale que sí, pero muéstrame el borrador antes.»
- 🔁 **Reactivar clientes:** «Planifica un mensaje para estos clientes que ya me escribieron.»

## Instálalo (2 pasos)

**1.** Necesitas:
- Windows con la app de WhatsApp abierta y vinculada (o Edge con WhatsApp Web abierto), y
- Node.js 18 o superior.

**2.** Agrega esto a la configuración de tu agente:

```json
"whatsapp-mcp": {
  "command": "npx",
  "args": ["-y", "@morakoku/whatsapp-mcp"]
}
```

Reinicia tu agente y listo: ya tiene las herramientas `wa_*`.

> ¿Tu agente usa otro formato de configuración (Claude, Codex, Cursor…)? Está todo explicado en [docs/REFERENCIA.md](docs/REFERENCIA.md#clientes).

## Tranquilo: tiene frenos

- **No envía nada sin permiso**: primero revisas con `dryRun`, y para enviar de verdad se confirma.
- **Sin spam**: límites por contacto, espera entre mensajes y lista blanca opcional.
- **Con registro**: cada envío queda anotado en `audit/`.
- **Campañas solo a quien ya te escribió**: nunca a números nuevos.

## ¿Problemas?

Mira [Solución de problemas](docs/REFERENCIA.md#solución-de-problemas) y las [herramientas disponibles](docs/REFERENCIA.md#herramientas).

## ¿Quieres ayudar?

¡Bienvenido! Lee [CONTRIBUTING.md](CONTRIBUTING.md) o busca una idea en [docs/IDEAS-CONTRIBUCION.md](docs/IDEAS-CONTRIBUCION.md).

## Licencia

[MIT](LICENSE) © Veyra Soluciones
