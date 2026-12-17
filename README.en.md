# whatsapp-mcp · Beta 0.1.1

[![CI](https://github.com/Morakoku/whatsapp-mcp/actions/workflows/ci.yml/badge.svg)](https://github.com/Morakoku/whatsapp-mcp/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)

**Give your AI the power to read and write in your WhatsApp.**

No QR, no new accounts: it uses the WhatsApp session already open on your PC. Works with any MCP-capable agent: OpenCode, Claude, Codex, Cursor…

## What you can ask it

- 📖 **Read:** "Read the last messages from Ana and summarize what she asked me."
- ✍️ **Send:** "Reply yes, but show me the draft first."
- 🔁 **Re-engage customers:** "Plan a message for these customers who already wrote to me."

## Install (2 steps)

**1.** You need:
- Windows with the WhatsApp desktop app open and linked (or Edge with WhatsApp Web open), and
- Node.js 18 or newer.

**2.** Add this to your agent's configuration:

```json
"whatsapp-mcp": {
  "command": "npx",
  "args": ["-y", "@morakoku/whatsapp-mcp"]
}
```

Restart your agent and you're done: it now has `wa_*` tools.

> Using another config format (Claude, Codex, Cursor…)? See [docs/REFERENCIA.md](docs/REFERENCIA.md#clientes).

## Don't worry: it has brakes

- **Nothing is sent without permission**: review with `dryRun` first, then confirm to actually send.
- **No spam**: per-contact limits, delays between messages and an optional allowlist.
- **Logged**: every send is recorded in `audit/`.
- **Campaigns only target people who already wrote to you**: never new numbers.

## Problems?

Check [troubleshooting](docs/REFERENCIA.md#solución-de-problemas) and the [tool reference](docs/REFERENCIA.md#herramientas).

## Want to help?

You're welcome! Read [CONTRIBUTING.md](CONTRIBUTING.md) or pick an idea from [docs/IDEAS-CONTRIBUCION.md](docs/IDEAS-CONTRIBUCION.md).

## License

[MIT](LICENSE) © Veyra Soluciones
